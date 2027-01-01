#!/usr/bin/env python3
"""Compares the lists with Kimai for many settings.

    COMPARE_USERS=name:password,... DATABASE_SHELL='mariadb ... kimai' \
        CLEAR_CACHE='...' python3 compare/scenarios.py [NAME ...]

Each file in `compare/scenarios` changes the test database. Its first comment
has the paths to compare. `DATABASE_SHELL` is a command that runs the SQL of
its input. `CLEAR_CACHE` is a command that deletes `var/cache/prod/pools` of
Kimai, because Kimai keeps the permissions there. With the comment
`-- signs in`, the users sign in with their passwords, for the pages that a
remember-me cookie does not permit. The script needs both servers, and it runs `reset.sql` after each
scenario. Use only a test database.
"""

import http.cookiejar
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request

from signed_in import COOKIE, NORMALIZERS, remember_me

# A random UUID, such as the name of a series.
RANDOM_ID = re.compile(r"\b[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\b"
                       # The id of a notice in JSON, also in HTML.
                       r"|(?<=\bid\":\")[0-9a-f]{32}\b|(?<=\bid&quot;:&quot;)[0-9a-f]{32}\b"
                       r"|(?<=-id=\")[0-9a-f]{32}\b"
                       # The key of a page for guests, and the hash of a password.
                       r"|(?<=[/\t])(?:[0-9a-f]{20}|[0-9a-f]{32}|[0-9a-f]{48})\b|(?<=\btoken\":\")[0-9a-f]{32}\b|(?<=\brecurrenceGroup\":\")[0-9a-f]{32}\b|\$2y\$13\$[./0-9A-Za-z]{53}")
FILES = pathlib.Path(__file__).resolve().parent / "scenarios"
SERVERS = {
    "Kimai": os.environ.get("REFERENCE_URL", "http://127.0.0.1:8001"),
    "port": os.environ.get("PORT_URL", "http://127.0.0.1:8002"),
}
LIST = "/en/timesheet/"
STORED = "SELECT user_id, type, name, content FROM kimai2_bookmarks;"


def sql(text: str) -> str:
    """Runs SQL in the test database."""
    command = shlex.split(os.environ["DATABASE_SHELL"])
    result = subprocess.run(command, input=text, capture_output=True, text=True)
    if result.returncode:
        sys.exit(f"The database reports: {result.stderr}")
    return result.stdout


def change(text: str) -> None:
    """Changes the test database for both servers, which lose their counts."""
    sql(text)
    shutil.rmtree(pathlib.Path(__file__).parent / "out" / "data" / "cache", ignore_errors=True)
    subprocess.run(shlex.split(os.environ["CLEAR_CACHE"]), check=True)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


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


class Browser:
    """A signed-in browser for one server."""

    def __init__(self, address: str, cookie: str):
        self.address = address
        jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPCookieProcessor(jar),
            NoRedirect,
        )
        host = urllib.parse.urlsplit(address).hostname or ""
        jar.set_cookie(
            http.cookiejar.Cookie(
                0, COOKIE, cookie, None, False, host, False, False, "/", True,
                False, None, False, None, None, {},
            )
        )

    def get(self, path: str) -> tuple[int, str, str]:
        """The status, the target of a redirect and the page."""
        try:
            answer = self.opener.open(self.address + path)
        except urllib.error.HTTPError as error:
            answer = error
        target = (answer.headers.get("Location") or "").replace(self.address, "")
        page = answer.read().decode(errors="replace").replace(self.address, "")
        return answer.status, target, page


def plain(page: str) -> list[str]:
    """The page without the differences that are accepted."""
    # The patterns are slow for a page with many empty lines.
    page = "\n".join(line.strip() for line in page.split("\n") if line.strip())
    for name, regex in NORMALIZERS.items():
        page = re.sub(regex, r"\1" if name == "running" else "", page)
    page = RANDOM_ID.sub("UUID", page)
    # One element on a line, so that a difference is easy to read.
    return [line.strip() for line in re.split(r"\n|(?<=>)", page) if line.strip()]


def differences(lines: list[str], other: list[str]) -> list[str]:
    """The differences of two pages. `difflib` is slow for the page of
    a week, which has the same select box many times."""
    if lines == other:
        return []
    with tempfile.TemporaryDirectory() as folder:
        files = [pathlib.Path(folder) / name for name in SERVERS]
        for file, text in zip(files, (lines, other)):
            file.write_text("\n".join(text) + "\n", encoding="utf-8")
        result = subprocess.run(["diff", "-U0", *files], capture_output=True, text=True, check=False)
    return result.stdout.splitlines()[2:]


def is_same(name: str, answers: list[tuple[int, str, str]]) -> bool:
    """Compares two answers and prints the first differences."""
    (status, target, page), (other_status, other_target, other_page) = answers
    lines = differences(plain(page), plain(other_page))
    same = (status, target) == (other_status, other_target) and not lines
    print("same     " if same else "DIFFERENT", name, status, target)
    if not same:
        print("  port:", other_status, other_target, *[line[:int(os.environ.get("LINE_WIDTH", "200"))] for line in lines[:int(os.environ.get("LINES_SHOWN", "12"))]], sep="\n  ")
    return same


def browsers_of(scenario: str, user: str, password: str, cookie: str) -> list[Browser]:
    """The signed-in browsers of a user for both servers."""
    browsers = [Browser(address, cookie) for address in SERVERS.values()]
    if "-- signs in\n" in scenario:
        for browser in browsers:
            browser.opener = sign_in(browser.address, user, password)
    return browsers


def compare_stored_search(cookie: str) -> list[bool]:
    """Stores, uses and removes a default search in one session."""
    search = "searchTerm=line&daterange=1/1/2026+-+4/30/2026&customers[]=1&billable=1&size=25"
    steps = [
        ("store", f"?{search}&order=ASC&setDefaultQuery=&page=3&_token=TOKEN"),
        ("use", ""),
        ("other search", "?searchTerm=over"),
        ("store with an error", "?size=7&setDefaultQuery=&_token=TOKEN"),
        ("wrong token", "?removeDefaultQuery=x&_token=wrong"),
        ("after the wrong token", ""),
        ("remove", "?removeDefaultQuery=x&_token=TOKEN"),
        ("after the removal", ""),
    ]
    answers = {}
    for server, address in SERVERS.items():
        sql("DELETE FROM kimai2_bookmarks;")
        browser = Browser(address, cookie)
        token = re.search(r'name="_token" value="([^"]+)"', browser.get(LIST)[2])
        if token is None:
            sys.exit(f"the list of {server} has no token")
        answers[server] = []
        for name, path in steps:
            answer = browser.get(LIST + path.replace("TOKEN", token[1]))
            answers[server].append((name, answer, sql(STORED)))
    results = []
    for (name, answer, rows), (_, other, other_rows) in zip(*answers.values()):
        results.append(is_same(f"stored search: {name}", [answer, other]))
        if rows != other_rows:
            print("  the database is different:", rows, other_rows, sep="\n")
            results.append(False)
    return results


def main() -> int:
    accounts = [account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(",")]
    cookies = {user: remember_me(user, password) for user, password in accounts}
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    names = sys.argv[1:] or sorted(file.stem for file in FILES.glob("*.sql"))
    results = []
    for name in names:
        scenario = (FILES / f"{name}.sql").read_text(encoding="utf-8")
        paths = re.findall(r"^-- (/.*)$", scenario, re.MULTILINE)
        change(reset + scenario)
        closed = dict.fromkeys(paths, True)
        try:
            for user, password in accounts:
                browsers = browsers_of(scenario, user, password, cookies[user])
                for path in paths:
                    answers = [browser.get(path) for browser in browsers]
                    results.append(is_same(f"{name}: {user} {path}", answers))
                    status, target, _ = answers[0]
                    closed[path] &= status == 403 or target.endswith("/login")
            if name == "reset":
                results.extend(compare_stored_search(next(iter(cookies.values()))))
        finally:
            change(reset)
        # Two equal refusals say nothing about a page.
        for path in (path for path, is_closed in closed.items() if is_closed):
            print(f"CLOSED for all users: {name}: {path}")
    print(f"{results.count(True)} of {len(results)} answers are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
