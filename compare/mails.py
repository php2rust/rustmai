#!/usr/bin/env python3
"""Compares the mails of Kimai with those of the port.

    MAIL_SERVERS=172.18.0.1:1031,127.0.0.1:1032 ... \\
        python3 compare/mails.py [NAME ...]

`MAIL_SERVERS` has the address where the script takes the mails of Kimai, and
the one for the port. The script is that mail server: nothing goes out. Start
both servers with `MAILER_URL=smtp://` and their address, the same
`MAILER_FROM`, with `TRUSTED_HOSTS=127.0.0.1`, and with the address of this
script (as each server sees it) in `TRUSTED_PROXIES`.

Each file `NAME.json` in `compare/mails` has a list of cases, and the file
`NAME.sql` next to it changes the settings first. A case has the `steps` of one
browser, which has the session of `user`, or no session without a `user`. A
step is a submission as in `forms.py`, a page to `open` (perhaps with
`headers`), or a `link`: the
number of the mail whose link the browser opens; it also opens the pages after
each redirect. A step can also have `sql`, or the address to `delete` in the
API. The text `{code}` in a field stands for the code of the app for the secret
on the page. `"browser": "new"` starts a browser without a session. The
script compares the answers, the mails and the rows of the database. See
`forms.py` for the other variables; `SHOW=1` prints the mails of Kimai. The
servers count the requests for a new password, so start both again before the
script. The cases of `no_hosts` need servers with an empty `TRUSTED_HOSTS`, and
they run only when the script gets this name. Use only a test database.
"""

import email
import email.policy
import hashlib
import html
import http.cookiejar
import json
import os
import pathlib
import re
import socketserver
import sys
import threading
import time
import urllib.error
import urllib.request

from exports import workbook
from forms import ROWS, forget, request, restore, snapshot, submit
from scenarios import FILES as SCENARIOS
from scenarios import SERVERS, Browser, NoRedirect, change, differences, is_same, plain, sign_in, sql
from sign_in import SOURCE_CODE
from two_factor import SECRET, code

FILES = pathlib.Path(__file__).resolve().parent / "mails"
# The cases for servers that do not know their own names.
NO_HOSTS = "no_hosts"
ACCOUNTS = r"""
SELECT id, confirmation_token IS NULL AS has_no_token,
  IF(TIMESTAMPDIFF(MINUTE, last_login, UTC_TIMESTAMP()) IN (0, 1), 'now', last_login) AS last_login,
  IF(TIMESTAMPDIFF(MINUTE, password_requested_at, UTC_TIMESTAMP()) IN (0, 1), 'now', password_requested_at) AS requested
FROM kimai2_users ORDER BY id;
"""
TODAY = time.strftime("%m/%d/%Y", time.gmtime())
# These columns have a time or a random value, and `ACCOUNTS` has them.
RANDOM_ROWS = [re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d(?=\t\d\t(?:now|\d{4}))"),
               re.compile(r"(?<=__pw_reset_link__\t)[0-9a-f]{64}"),
               re.compile(r"(?<=email_sent_date\t)[\dT:-]{19}"),
               re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}(?=\+00:00)")]
LINK = re.compile(r'href="(http[^"]+)"')
# The random or signed parts of a link.
SECRETS = [(re.compile(r"(/register/confirm/)[\w-]+"), r"\1TOKEN"), (re.compile(r"\b(hash=)[\w%.~+-]+"), r"\1HASH"),
           (re.compile(r"\b(expires=)\d+"), r"\1TIME"),
           # The time of a mail that was sent now, in a list.
           (re.compile(rf"(?<={TODAY} )\d+:\d\d [AP]M"), "NOW")]
# Symfony 8 gives an id to the errors of a form.
ERROR_ID = re.compile(r'(?<=alert-danger d-block") id="\w+_error\d+"')
# The port does not have the logo of Kimai, nor the space below it.
LOGO = re.compile(r'(?s)<img class="kimai-logo".*?</table>')
# The API takes the session of a browser only from the page itself.
SCRIPT = {"Sec-Fetch-Site": "same-origin"}
HEADERS = ["From", "To", "Cc", "Reply-To", "Subject", "MIME-Version"]


class MailServer(socketserver.ThreadingTCPServer):
    """A mail server that keeps the mails."""

    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, address: str):
        host, port = address.rsplit(":", 1)
        super().__init__((host, int(port)), Session)
        self.mails: list[tuple[list[str], str]] = []
        threading.Thread(target=self.serve_forever, daemon=True).start()


class Session(socketserver.StreamRequestHandler):
    """The commands of SMTP that a client without TLS sends."""

    def handle(self):
        self.answer("220 compare")
        envelope: list[str] = []
        for line in self.rfile:
            command = line.decode().strip()
            verb = command[:4].upper()
            if verb in ("MAIL", "RCPT"):
                envelope.append(command)
            if verb == "DATA":
                self.answer("354 send the mail")
                self.server.mails.append((envelope, self.content()))
                envelope = []
            elif verb == "QUIT":
                self.answer("221 bye")
                return
            if "refused@" in command:
                self.answer("550 no such address")
            else:
                self.answer("250 ok")

    def answer(self, text: str):
        self.wfile.write(f"{text}\r\n".encode())

    def content(self) -> str:
        lines = []
        for line in self.rfile:
            if line == b".\r\n":
                break
            lines.append(line.removeprefix(b".").decode())
        return "".join(lines)


def text_of(mail: tuple[list[str], str], address: str) -> str:
    """The parts of a mail that must be the same."""
    envelope, content = mail
    message = email.message_from_string(content, policy=email.policy.SMTP)
    # The raw headers show the encoding.
    raw = email.message_from_string(content, policy=email.policy.compat32)
    lines = envelope + [f"{name}: {raw[name]}" for name in HEADERS if raw[name]]
    for part in message.walk():
        if part.get_content_disposition() == "attachment":
            content = part.get_payload(decode=True)
            # The two programs make other PDF files.
            digest = "a PDF" if content.startswith(b"%PDF") else hashlib.sha256(content).hexdigest()
            if "spreadsheetml" in part["Content-Type"]:
                digest = "\n".join(["a workbook", *workbook(content)])
            lines.append(f"{part['Content-Type']}, {part['Content-Disposition']}, {digest}")
            continue
        if part.get_content_maintype() != "text":
            continue
        lines.append(f"{part['Content-Type']}, {part['Content-Transfer-Encoding']}")
        body = LOGO.sub("", part.get_content())
        if part.get_content_type() == "text/plain":
            # Symfony 6.4 leaves the entities of the HTML in the text.
            body = html.unescape(body)
        # The place of the logo leaves empty lines in the text.
        lines.extend(line.strip() for line in body.splitlines() if line.strip())
    text = "\n".join(lines).replace(address, "http://SERVER").replace(address.replace("http:", "https:"), "https://SERVER")
    for pattern, replacement in SECRETS:
        text = pattern.sub(replacement, text)
    return text


def new_browser(address: str) -> Browser:
    """A browser without a session."""
    browser = Browser(address, "")
    # A server behind a proxy with TLS makes secure cookies.
    policy = http.cookiejar.DefaultCookiePolicy(secure_protocols=("http", "https"))
    browser.opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar(policy)), NoRedirect)
    return browser


def delete(browser: Browser, path: str) -> tuple[int, str, str]:
    """Deletes something with the API."""
    try:
        answer = browser.opener.open(urllib.request.Request(browser.address + path, headers=SCRIPT, method="DELETE"))
    except urllib.error.HTTPError as error:
        answer = error
    return answer.status, "", answer.read().decode()


def follow(browser: Browser, path: str, headers: dict[str, str] | None = None) -> list[tuple[int, str, str]]:
    """Opens a page, and the pages after each redirect."""
    answers = [request(browser, path, None, headers or {})]
    while answers[-1][1].startswith("/") and len(answers) < 6:
        answers.append(request(browser, answers[-1][1], None, {}))
    return answers


def run(case: dict, address: str, server: MailServer, accounts: dict[str, str]):
    """The answers and the mails of a case for one server."""
    server.mails.clear()
    browser = new_browser(address)
    if user := case.get("user"):
        browser.opener = sign_in(address, user, accounts[user])
    answers = []
    for step in case["steps"]:
        if step.get("browser") == "new":
            browser = new_browser(address)
        if "sql" in step:
            sql(step["sql"])
        elif "link" in step:
            if len(server.mails) <= step["link"]:
                answers.append((0, "(no mail)", ""))
                continue
            message = email.message_from_string(server.mails[step["link"]][1], policy=email.policy.SMTP)
            page = message.get_body(("html",)).get_content()
            link = LINK.search(page)[1].replace("&amp;", "&").removeprefix(address)
            answers.extend(follow(browser, link + step.get("add", "")))
        elif "open" in step:
            answers.extend(follow(browser, step["open"], step.get("headers", {})))
        elif "token" in step:
            # A form that a script of the page sends.
            page = request(browser, step["page"], None, {})[2]
            token = re.search(rf'id="{step["token"]}-token" data-value="([^"]+)"', page)
            fields = [*step["fields"].items(), ("_token", token[1] if token else "missing")]
            answers.append(request(browser, step["path"], fields, {}))
            answers.extend(follow(browser, answers[-1][1]))
        elif "delete" in step:
            answers.append(delete(browser, step["delete"]))
        else:
            fields = dict(step.get("fields", {}))
            if fields.get("code") == "{code}":
                fields["code"] = code(SECRET.search(request(browser, step["path"], None, {})[2])[2])
            answers.extend(submit(browser, step | {"fields": fields}))
    return answers, [text_of(mail, address) for mail in server.mails]


def hide(text: str) -> str:
    """An address or a page without its random parts."""
    text = SECRET.sub(r"\1SECRET<", ERROR_ID.sub("", SOURCE_CODE.sub("", text)))
    for pattern, replacement in SECRETS:
        text = pattern.sub(replacement, text)
    return text


def compare(name: str, case: dict, servers: list[MailServer], accounts: dict[str, str]) -> bool:
    """Compares one case."""
    results, mails, rows = [], [], []
    for address, server in zip(SERVERS.values(), servers):
        try:
            answers, sent = run(case, address, server, accounts)
            results.append([(status, hide(target), hide(page)) for status, target, page in answers])
            mails.append(sent)
            text = sql(ROWS + ACCOUNTS)
            for pattern in RANDOM_ROWS:
                text = pattern.sub("*", text)
            rows.append(text)
        finally:
            restore()
    title = f"{name}: {case['name']}"
    same = len(results[0]) == len(results[1])
    for step, pair in enumerate(zip(*results)):
        same &= is_same(f"{title}, {step}", list(pair))
    if len(mails[0]) != case.get("mails", 1):
        print(f"UNEXPECTED {title}: Kimai sends {len(mails[0])} mails")
        same = False
    for one, other in zip(*mails):
        if lines := differences(plain(one), plain(other)):
            print(f"DIFFERENT {title}: a mail", *[line[:300] for line in lines[:20]], sep="\n  ")
            same = False
    if len(mails[0]) != len(mails[1]):
        print(f"DIFFERENT {title}: Kimai sends {len(mails[0])} mails, the port {len(mails[1])}")
        same = False
    if rows[0] != rows[1]:
        print(f"DIFFERENT {title}: the database", *differences(rows[0].splitlines(), rows[1].splitlines())[:20], sep="\n  ")
        same = False
    if os.environ.get("SHOW"):
        print(*mails[0], sep="\n---\n")
    return same


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    servers = [MailServer(address) for address in os.environ["MAIL_SERVERS"].split(",")]
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    results = []
    for name in sys.argv[1:] or sorted(file.stem for file in FILES.glob("*.json") if file.stem != NO_HOSTS):
        settings = FILES / f"{name}.sql"
        change(reset + (settings.read_text(encoding="utf-8") if settings.exists() else ""))
        snapshot()
        restore()
        try:
            for case in json.loads((FILES / f"{name}.json").read_text(encoding="utf-8")):
                results.append(compare(name, case, servers, accounts))
        finally:
            restore()
            forget()
            change(reset)
    print(f"{results.count(True)} of {len(results)} cases are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
