#!/usr/bin/env python3
"""Compares the two-factor login of the port with that of Kimai.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        REFERENCE_COMMAND='docker exec -e COLUMNS=500 kimai bin/console' \\
        python3 compare/two_factor.py

The script uses the same database and variables as `forms.py`, and it makes the
codes of the authenticator app. It gives `worker` a secret, and it removes the
secret at the end. The last part sends too many wrong codes for `lead`: the
port keeps the count for five minutes, so start the port again before you run
the script a second time in this time.
"""

import base64
import hashlib
import hmac
import os
import re
import shlex
import struct
import subprocess
import sys
import time

from scenarios import FILES, change, sql
from sign_in import Comparison, forms, new_clients, view
from signed_in import NORMALIZERS

# What `signed_in.py` also leaves out, for the same reasons.
KNOWN_DIFFERENCES = ["token", "locale-example", "manual", "field-group"]
PAGE = "/en/profile/worker/2fa"
FORM = "/en/auth/2fa"
CHECK = "/en/auth/2fa_check"
HOME = "/en/homepage"
SECRET = re.compile(r'(class="d-none">)([A-Z2-7]+)<')
PICTURE = re.compile(r"data:image/png;base64,[A-Za-z0-9+/=]+")
TOKEN = re.compile(r'(id="\w*_?_token" name="[^"]*\[_token\]"[^>]*value="|name="_csrf_token" value=")[^"]+')
# A form shows the code again; each server has a secret of its own.
CODE = re.compile(r'value="(?!000000)\d{6}"')


def code(secret, moment=0):
    """The code of the authenticator app, now or some seconds later."""
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    counter = struct.pack(">Q", int(time.time() + moment) // 30)
    digest = hmac.new(key, counter, hashlib.sha1).digest()
    offset = digest[-1] & 15
    number = struct.unpack(">I", digest[offset:offset + 4])[0] & 0x7FFFFFFF
    return f"{number % 1000000:06d}"


class TwoFactorComparison(Comparison):
    def view(self, client, answer):
        text = TOKEN.sub(r"\1TOKEN", view(client, answer))
        text = CODE.sub('value="CODE"', text)
        for name in KNOWN_DIFFERENCES:
            text = re.sub(NORMALIZERS[name], "", text)
        return PICTURE.sub("PICTURE", SECRET.sub(r"\1SECRET<", text))


class Flow:
    """The same steps in a browser for each server."""

    number = 0

    def __init__(self, comparison, name, accounts, user="worker"):
        self.comparison, self.name, self.user = comparison, name, user
        self.password = accounts[user]
        self.clients = new_clients()

    def step(self, name, method, path, forms_=(None, None), headers=None):
        return self.comparison.both(
            f"{self.name}: {name}", self.clients, method, path, forms_, headers
        )

    def get(self, path, name=None, headers=None):
        return self.step(name or path, "GET", path, headers=headers)

    def use_new_secret(self):
        """Gives the user another secret, because each code is valid one time."""
        Flow.number += 1
        digest = hashlib.sha256(f"compare {Flow.number} {time.time()}".encode()).digest()
        self.secret = base64.b32encode(digest).decode().rstrip("=")
        sql("UPDATE kimai2_users SET totp_enabled = 1, "
            f"totp_secret = '{self.secret}' WHERE username = '{self.user}';")

    def sign_in(self, language="en"):
        """Sends the password."""
        pages = [client.request("GET", f"/{language}/login") for client in self.clients]
        sent = forms(self.clients, pages, self.user, self.password)
        return self.step("password", "POST", f"/{language}/login_check", sent)

    def send(self, name, text, path=CHECK, **fields):
        """Sends a code."""
        return self.step(name, "POST", path, ({"_auth_code": text, **fields},) * 2)

    def send_form(self, name, pages, prefix, path, fields, token=None):
        """Sends a form of a profile with the token of its page."""
        sent = []
        for page in pages:
            found = re.search(rf'name="{prefix}\[_token\]"[^>]*value="([^"]+)"', page[2])
            values = {key: value(page[2]) if callable(value) else value for key, value in fields.items()}
            sent.append({**values, f"{prefix}[_token]": token or (found[1] if found else "")})
        return self.step(name, "POST", path, tuple(sent))


def rows(user):
    """What the database has after a change."""
    return sql("SELECT totp_enabled, LENGTH(totp_secret), signature_date IS NULL FROM kimai2_users "
               f"WHERE username = '{user}';")


def activation(comparison, accounts):
    """The page of a profile: a new secret, the first code and the end."""
    flow = Flow(comparison, "profile", accounts)
    flow.sign_in()
    prefix = "user_two_factor"
    field = f"{prefix}[code]"
    for path in [PAGE, "/de/profile/worker/2fa", "/en/profile/lead/2fa", "/en/profile/none/2fa"]:
        flow.get(path)
    pages = flow.get(PAGE, "page again")
    secrets = [SECRET.search(page[2])[2] for page in pages]
    print("the secret stays the same:", all(
        SECRET.search(client.request("GET", PAGE)[2])[2] == secret
        for client, secret in zip(flow.clients, secrets)))
    for name, text in [("no code", ""), ("wrong code", "000000"), ("text", "abc"), ("old code", None)]:
        value = text if text is not None else lambda page: code(SECRET.search(page)[2], -120)
        pages = flow.send_form(name, pages, prefix, PAGE, {field: value})
    flow.send_form("wrong token", pages, prefix, PAGE, {field: "000000"}, token="nope")

    # Each server gets the form after the other one, because the database is the same.
    results = []
    for index, client in enumerate(flow.clients):
        sql("UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL, signature_date = NULL "
            "WHERE username = 'worker';")
        page = client.request("GET", PAGE)
        token = re.search(rf'name="{prefix}\[_token\]"[^>]*value="([^"]+)"', page[2])[1]
        text = code(SECRET.search(page[2])[2])
        fields = {field: f" {text[:3]} {text[3:]} ", f"{prefix}[_token]": token}
        answers = [client.request("POST", PAGE, fields)]
        database = [rows("worker")]
        answers += [client.request("GET", PAGE), client.request("GET", HOME)]
        for path, sent in [(f"{PAGE}_deactivate", {"form[_token]": "nope"}), (f"{PAGE}_deactivate", None)]:
            page = client.request("GET", PAGE)
            token = re.search(r'name="form\[_token\]"[^>]*value="([^"]+)"', page[2])[1]
            answers.append(client.request("POST", path, sent or {"form[_token]": token}))
            database.append(rows("worker"))
        answers.append(client.request("GET", PAGE))
        results.append((answers, database))
    (expected, expected_rows), (actual, actual_rows) = results
    names = ["right code", "active page", "home", "wrong token of the end", "end", "page after the end"]
    for name, *answers in zip(names, expected, actual):
        comparison.check(f"profile: {name}", flow.clients, answers)
    if expected_rows != actual_rows:
        print("the database is different:", expected_rows, actual_rows)
        comparison.failed.append("profile: rows")

    boss = Flow(comparison, "boss", accounts, "boss")
    boss.sign_in()
    boss.get(PAGE, "page of a user without a code")
    boss.get("/en/profile/boss/2fa")
    flow.use_new_secret()
    boss.get(PAGE, "page of a user with a code")
    lead = Flow(comparison, "lead", accounts, "lead")
    lead.sign_in()
    lead.get(PAGE)


def login(comparison, accounts):
    """The login with a password and a code."""
    guest = Flow(comparison, "guest", accounts)
    guest.get(FORM)
    guest.get(CHECK)
    guest.send("a code", "123456")

    flow = Flow(comparison, "login", accounts)
    flow.use_new_secret()
    flow.get("/en/timesheet/", "page before the login")
    flow.sign_in()
    flow.send("a code before the form", code(flow.secret))
    for path in ["/", HOME, "/en/timesheet/?page=2", "/en/login", "/en/profile/worker", "/api/ping", "/en/nope",
                 FORM, "/de/auth/2fa", f"{FORM}?preferProvider=totp", f"{FORM}?preferProvider=nope", CHECK]:
        flow.get(path)
    flow.get("/en/customer/", "script", headers={"X-Requested-With": "XMLHttpRequest"})
    flow.send("wrong code", "000000")
    flow.get(FORM, "form after a wrong code")
    flow.get(FORM, "form without the error")
    flow.send("no code", "")
    flow.get("/ja/auth/2fa", "error in Japanese")
    text = code(flow.secret)
    flow.send("right code", f"{text[:3]} {text[3:]}")
    for path in ["/", HOME, FORM, "/en/timesheet/", "/en/profile/worker/edit"]:
        flow.get(path, f"signed in {path}")
    flow.send("a code after the login", text)
    for client in flow.clients:
        client.cookies.pop("KIMAI_SESSION", None)
    flow.get(HOME, "remembered")
    flow.sign_in()
    flow.get("/en/profile/worker/edit", "password without a code")

    again = Flow(comparison, "same code", accounts)
    again.secret = flow.secret
    again.sign_in("de")
    again.get("/de/auth/2fa")
    again.send("used code", text)
    again.get(FORM, "form after a used code")
    again.get("/en/logout")
    again.get(HOME, "after the logout")


def link(comparison, accounts):
    """A login link needs the code too."""
    address = sql("SELECT email FROM kimai2_users WHERE username = 'worker';").split()[-1]
    command = shlex.split(os.environ["REFERENCE_COMMAND"]) + ["kimai:user:login-link", address]
    output = subprocess.run(command, check=True, capture_output=True, text=True).stdout
    path = re.search(r"(?:/en)?/auth/link/check\?\S+", output)[0]
    for name in ["link", "link with a code"]:
        flow = Flow(comparison, name, accounts)
        if name != "link":
            flow.use_new_secret()
        flow.get(path, "sign-in")
        flow.get(HOME)
        flow.get("/en/timesheet/")
        if name != "link":
            flow.get(FORM)
            flow.send("right code", code(flow.secret))
            flow.get(HOME, "after the code")
    sql("UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL WHERE username = 'worker';")


def expire():
    """Moves the logins that are in progress to the past."""
    sql("UPDATE kimai2_sessions SET data = REPLACE(data, 'initiated_at\";i:17', 'initiated_at\";i:16');")


def time_limit(comparison, accounts):
    """A code that comes too late."""
    for name, path in [("form", FORM), ("page", "/en/timesheet/"), ("code", None)]:
        flow = Flow(comparison, f"late {name}", accounts)
        flow.use_new_secret()
        flow.get("/en/tags/", "page before the login")
        flow.sign_in()
        flow.get(FORM)
        expire()
        if path:
            flow.get(path, "after the time limit")
        else:
            flow.send("after the time limit", code(flow.secret))
        flow.get(FORM, "form again")
        flow.sign_in()
        flow.get(FORM, "second form")
        flow.send("right code", code(flow.secret))
        flow.get(HOME)


def throttling(comparison, accounts):
    """Too many wrong codes."""
    flow = Flow(comparison, "too many", accounts, "lead")
    flow.use_new_secret()
    flow.sign_in()
    flow.get(FORM)
    for number in range(6):
        flow.send(f"wrong code {number}", "000000")
    flow.get(FORM, "form after too many codes")
    flow.send("right code", code(flow.secret))
    flow.get(FORM, "form after the right code")


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    before = (
        "UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL, signature_date = NULL "
        "WHERE username IN ('worker', 'lead');"
    )
    change(reset + before)
    comparison = TwoFactorComparison()
    try:
        for part in [link, activation, login, time_limit, throttling]:
            part(comparison, accounts)
    finally:
        change(reset + before)
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
