#!/usr/bin/env python3
"""Sends the same API requests to Kimai and to the port.

    COMPARE_USERS=worker:password,lead:password,boss:password \
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 compare/api.py [NAME ...]

Each file `NAME.json` in `compare/api` has a list of requests, and the file
`NAME.sql` next to it, if there is one, changes the settings first. A request
has a method, a path, and perhaps a JSON body, more headers, and the kind of
the session: `full` (after the sign-in form, the default), `remembered` (only
the remember-me cookie) or `none`. The script compares the status, the headers
and the body of the answer and the rows of the database, and it brings the
rows back after each request. `SHOW=1` also prints the answers of Kimai.
Use only a test database.
"""

import datetime
import http.cookiejar
import json
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

from forms import ROWS, forget, restore, snapshot
from scenarios import FILES as SCENARIOS
from scenarios import SERVERS, Browser, NoRedirect, change, sql
from signed_in import remember_me

FILES = pathlib.Path(__file__).resolve().parent / "api"
# The headers that the web server adds, or that have a time.
IGNORED = {"date", "server", "connection", "transfer-encoding", "content-length", "vary",
           "x-powered-by", "set-cookie", "keep-alive"}


def sign_in(address: str, user: str, password: str) -> urllib.request.OpenerDirector:
    """A browser after the sign-in with the form."""
    opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}),
        urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
        NoRedirect,
    )
    page = opener.open(f"{address}/en/login").read().decode()
    token = re.search(r'name="_csrf_token"[^>]*value="([^"]+)"', page)
    if token is None:
        sys.exit("the sign-in page has no token")
    form = {"_username": user, "_password": password, "_csrf_token": token[1]}
    try:
        opener.open(f"{address}/en/login_check", urllib.parse.urlencode(form).encode())
    except urllib.error.HTTPError as answer:
        if "login" in (answer.headers.get("Location") or ""):
            sys.exit(f"{user} cannot sign in at {address}")
    return opener


def without_now(body: str) -> str:
    """The body with `now` for each time of the last minute."""
    def write(time: re.Match) -> str:
        moment = datetime.datetime.strptime(time[0], "%Y-%m-%dT%H:%M:%S%z")
        age = datetime.datetime.now(datetime.timezone.utc) - moment
        return "now" if abs(age.total_seconds()) < 60 else time[0]

    return re.sub(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d{4}", write, body)


def send(opener: urllib.request.OpenerDirector, address: str, case: dict) -> tuple[int, dict, str]:
    """The status, the headers and the body of the answer."""
    headers = {"X-Requested-With": "Kimai", **case.get("headers", {})}
    data = None
    if "json" in case:
        data = json.dumps(case["json"]).encode()
        headers.setdefault("Content-Type", "application/json")
    elif "body" in case:
        data = case["body"].encode()
    headers = {name: value for name, value in headers.items() if value is not None}
    query = urllib.request.Request(address + case["path"], data, headers, method=case["method"])
    try:
        answer = opener.open(query)
    except urllib.error.HTTPError as error:
        answer = error
    kept = {name.lower(): value.replace(address, "") for name, value in answer.headers.items()
            if name.lower() not in IGNORED}
    # It is the time of the answer.
    if "expires" in kept:
        kept["expires"] = "now"
    body = answer.read().decode()
    # Symfony 8 also gives the reason of a refused token in the body.
    if "www-authenticate" in kept:
        body, kept["content-type"] = "", ""
    return answer.status, kept, without_now(body)


def compare(name: str, case: dict, browsers: dict) -> bool:
    """Compares one request."""
    answers, rows = [], []
    for address in SERVERS.values():
        opener = browsers[address, case.get("user", "worker"), case.get("session", "full")]
        try:
            answers.append(send(opener, address, case))
            rows.append(sql(ROWS))
        finally:
            restore()
    same = answers[0] == answers[1] and rows[0] == rows[1]
    print("same     " if same else "DIFFERENT", f"{name}: {case['name']}", answers[0][0])
    if not same or os.environ.get("SHOW"):
        print("  Kimai:", *answers[0], sep="\n    ")
    if answers[0] != answers[1]:
        print("  port:", *answers[1], sep="\n    ")
    if rows[0] != rows[1]:
        lines = [set(text.splitlines()) for text in rows]
        print("  the database is different:")
        print(*(f"  Kimai: {line}" for line in sorted(lines[0] - lines[1])), sep="\n")
        print(*(f"  port:  {line}" for line in sorted(lines[1] - lines[0])), sep="\n")
    return same


def main() -> int:
    accounts = [account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(",")]
    browsers = {}
    for user, password in accounts:
        cookie = remember_me(user, password)
        for address in SERVERS.values():
            browsers[address, user, "full"] = sign_in(address, user, password)
            browsers[address, user, "none"] = Browser(address, "").opener
            browsers[address, user, "remembered"] = Browser(address, cookie).opener
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    results = []
    for name in sys.argv[1:] or sorted(file.stem for file in FILES.glob("*.json")):
        settings = FILES / f"{name}.sql"
        change(reset + (settings.read_text(encoding="utf-8") if settings.exists() else ""))
        snapshot()
        try:
            for case in json.loads((FILES / f"{name}.json").read_text(encoding="utf-8")):
                results.append(compare(name, case, browsers))
        finally:
            restore()
            forget()
            change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
