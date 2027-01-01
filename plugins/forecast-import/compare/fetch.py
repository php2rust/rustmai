#!/usr/bin/env python3
"""Compares how the page and the command read the data of Forecast.

    COMPARE_USERS=boss:password FORECAST_FILES=/tmp/forecast FORECAST_ADDRESS=172.18.0.1 \\
        REFERENCE_CONSOLE='docker exec -i ... php /opt/kimai/bin/console' PORT_CONSOLE='rustmai-with-plugins' \\
        MORE_TABLES=kimai2_planner_reservations,... DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/forecast-import/compare/fetch.py [STEP ...]

The script is the server of Forecast at port 443 of `FORECAST_ADDRESS`. Put the
name `api.forecastapp.com` with this address in the file `/etc/hosts` of both
computers. `python3 plugins/forecast-import/compare/fetch.py files` makes the
certificates in the new directory `FORECAST_FILES`. Both programs must trust
`ca.crt` there: copy it to `/usr/local/share/ca-certificates/` of Kimai and run
`update-ca-certificates`, and give the port `SSL_CERT_FILE`. Both need the same
`APP_SECRET`, because the token is stored with it. `MORE_TABLES` has the tables
of the planner and of this plugin. Each step begins with the same database, and
the script compares the pages, the output, the requests to Forecast and the
rows. See `compare/forms.py` for the other variables. Use only a test database.
"""

import http.server
import json
import os
import pathlib
import re
import shlex
import ssl
import subprocess
import sys
import threading
import types
import urllib.parse

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

from console import OWN_LINES  # noqa: E402
from forms import ROWS, forget, request, restore, snapshot  # noqa: E402
from scenarios import FILES, SERVERS, change, differences, plain, sign_in, sql  # noqa: E402

DIRECTORY = pathlib.Path(os.environ["FORECAST_FILES"])
HOST = "api.forecastapp.com"
PAGE, FORM = "/en/admin/forecast-import", "connect_form"
DATA = (HERE / "pages.sql").read_text(encoding="utf-8")
# The stored token is encrypted with random bytes.
ENCRYPTED = re.compile(r"(?<=\t)[\w+/]{56,}={0,2}(?=\t)")
TABLES = "SELECT id, account_id, LENGTH(encrypted) FROM kimai2_forecast_import_token; SELECT id, account_id, payload FROM kimai2_forecast_import_snapshot;"
NOW = re.compile(r"\d{4}-\d\d-\d\d[ T]\d\d:\d\d(?::\d\d)?(?:\+00:00)?")


def stored() -> dict:
    """The lists of Forecast that are also in the cases of the pages."""
    payload = re.search(r"'(\{\"account_id\".*\})'\);", DATA)[1]
    return json.loads(payload.replace("''", "'").replace("\\\\", "\\"))


LISTS = stored()
ANSWERS = {
    "/whoami": {"current_user": {"id": 1}},
    **{f"/{name}": {name: LISTS[name]} for name in ("people", "placeholders", "clients", "projects", "assignments")},
}


class Forecast(http.server.BaseHTTPRequestHandler):
    """Answers as the server of Forecast, and keeps the requests."""

    answers: dict = {}
    requests: list = []

    def do_GET(self) -> None:
        path, _, query = self.path.partition("?")
        names = ("Authorization", "Forecast-Account-ID", "Accept")
        self.requests.append(" ".join([self.headers["Host"], path, query, *(f"{name}: {self.headers[name]}" for name in names)]))
        answer = self.answers.get(path, (404, {}))
        status, data = answer if isinstance(answer, tuple) else (200, answer)
        content = (data if isinstance(data, str) else json.dumps(data)).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *_) -> None:
        pass


def make_files() -> None:
    """The certificates of an authority and of the server."""
    def openssl(*arguments, content=None):
        return subprocess.run(["openssl", *map(str, arguments)], input=content, check=True, capture_output=True).stdout

    DIRECTORY.mkdir()
    ca, key = DIRECTORY / "ca.crt", DIRECTORY / "ca.key"
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", ca, "-days", 30, "-subj", "/CN=Compare Forecast CA")
    question = openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", DIRECTORY / "server.key", "-subj", "/CN=forecast")
    (DIRECTORY / "names").write_text(f"subjectAltName=DNS:{HOST}\nbasicConstraints=CA:FALSE\n", encoding="utf-8")
    openssl("x509", "-req", "-CA", ca, "-CAkey", key, "-out", DIRECTORY / "server.crt", "-days", 30, "-extfile", DIRECTORY / "names", content=question)


def serve() -> None:
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(DIRECTORY / "server.crt", DIRECTORY / "server.key")
    server = http.server.ThreadingHTTPServer((os.environ["FORECAST_ADDRESS"], 443), Forecast)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def neutral(session, text: str) -> str:
    """A text without the address of the server and without the time of now."""
    port = urllib.parse.urlsplit(session.address).port
    return NOW.sub("TIME", re.sub(rf"(127\.0\.0\.1(?::|%3A)){port}", r"\1PORT", text))


def fetch(session, path: str, fields=None) -> list[str]:
    """An answer as lines of text, with the page after a redirect."""
    status, target, page = request(session, path, fields, {})
    lines = [f"status {status} {neutral(session, target)}"]
    if target.startswith("/"):
        return lines + fetch(session, target)
    return lines + plain(neutral(session, page))


def read(session, **changes) -> list[str]:
    """Sends the form that reads the data; `None` leaves a field out."""
    fields = {
        "accountId": "123456", "token": " secret&1 ", "remember": "1", "begin": "4/27/2026", "end": "7/31/2026", "assignmentNotes": "1", **changes,
    }
    page = request(session, PAGE, None, {})[2]
    fields["_token"] = re.search(rf'name="{FORM}\[_token\]"[^>]*value="([^"]+)"', page)[1]
    return fetch(session, PAGE, [(f"{FORM}[{name}]", value) for name, value in fields.items() if value is not None])


def again(session, **changes) -> list[str]:
    """Stores a token, and reads again with it."""
    first = read(session)[:1]
    return first + read(session, token="", **changes)


def remembered(one, other) -> list[str]:
    """One server reads with the token that the other one stored."""
    first = read(one)[:1]
    return first + read(other, token="")


def command(session, *arguments) -> list[str]:
    """The output of the command."""
    line = [*shlex.split(session.console), "kimai:forecast-import", *arguments, "--no-ansi"]
    result = subprocess.run(line, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=False)
    lines = [line for line in (result.stdout + result.stderr).splitlines() if not OWN_LINES.match(line)]
    lines = [re.sub(r"[ -]{2,}", "  ", line).strip() for line in lines]
    return [f"exit code {result.returncode}", *(NOW.sub("TIME", line) for line in lines if line)]


def after_page(session, *arguments) -> list[str]:
    """Stores a token with the page, and runs the command."""
    return read(session)[:1] + command(session, *arguments)


def steps() -> list[tuple]:
    """The name, the change of the database, the other answers of Forecast and the action of each step."""
    moved = json.loads(json.dumps(LISTS))
    moved["assignments"] = [*moved["assignments"][3:], {**moved["assignments"][0], "allocation": 3600}]
    moved["people"] = moved["people"][1:]
    later = {f"/{name}": {name: moved[name]} for name in ("people", "assignments")}
    wrong = {"assignments": [{"id": 1}, 5, {"name": "no id"}]}
    range_ = ("--begin=2026-04-27", "--end=2026-07-31")
    return [
        ("first data", "", {}, read),
        ("data again", DATA, later, read),
        ("long period", "", {}, lambda s: read(s, begin="1/1/2026", end="3/1/2027")),
        ("period of 180 days", "", {}, lambda s: read(s, begin="1/1/2026", end="6/29/2026")),
        ("period of 181 days", "", {}, lambda s: read(s, begin="1/1/2026", end="6/30/2026")),
        ("token not stored", "", {}, lambda s: read(s, remember=None)),
        ("token is stored, other notes", "", {}, lambda s: again(s, assignmentNotes=None, projectNotes="1")),
        ("stored token, other account", "", {}, lambda s: again(s, accountId="654321")),
        ("stored token, then a token that is not stored", "", {}, lambda s: read(s)[:1] + read(s, remember=None)),
        ("no token", "", {}, lambda s: read(s, token="")),
        ("refused", DATA, {"/whoami": (401, {})}, read),
        ("forbidden", "", {"/people": (403, {})}, read),
        ("unknown account", "", {"/whoami": (404, {})}, read),
        ("unknown path", "", {"/clients": (404, {})}, read),
        ("error of the server", "", {"/projects": (500, "<p>no</p>")}, read),
        ("redirect", "", {"/projects": (302, "")}, read),
        ("no JSON", "", {"/whoami": "<p>no</p>"}, read),
        ("empty answer", "", {"/whoami": ""}, read),
        ("no list", "", {"/placeholders": {"people": []}}, read),
        ("list is null", "", {"/placeholders": {"placeholders": None}}, read),
        ("no field", "", {"/assignments": wrong}, read),
        ("empty lists", "", {f"/{name}": {name: []} for name in LISTS if f"/{name}" in ANSWERS}, read),
        ("command", "", {}, lambda s: after_page(s, "--fetch", *range_)),
        ("command, default period", "", {}, lambda s: after_page(s, "--fetch", "--dry-run")),
        ("command without a token", "", {}, lambda s: command(s, "--fetch")),
        ("command, wrong day", "", {}, lambda s: after_page(s, "--fetch", "--begin=x")),
        ("command, wrong order", "", {}, lambda s: after_page(s, "--fetch", "--begin=2026-05-01", "--end=2026-04-01")),
        ("command, refused", "", {"/people": (401, {})}, lambda s: command(s, "--fetch")),
    ]


# The steps that stop before a request to Forecast.
WITHOUT_REQUEST = ("no token", "command without a token")


def result(step: tuple, session) -> list[str]:
    """What a step does with one server."""
    name, before, answers, action = step
    restore()
    change(before)
    Forecast.answers, Forecast.requests = {**ANSWERS, **answers}, []
    lines = action(session)
    if not Forecast.requests and name not in WITHOUT_REQUEST:
        print("UNEXPECTED: no request to Forecast")
    rows = [NOW.sub("TIME", ENCRYPTED.sub("ENCRYPTED", line)) for line in sql(ROWS + TABLES).splitlines()]
    return [*lines, *Forecast.requests, *rows]


def compare(step: tuple, sessions: list) -> bool:
    found = differences(*(result(step, session) for session in sessions))
    print("DIFFERENT" if found else "same     ", step[0], *[line[:400] for line in found[:16]], sep=" " if not found else "\n  ")
    return not found


def other_server(sessions: list) -> bool:
    """A token that one server stores is good for the other one."""
    one, other = (result(("", "", {}, lambda _, pair=pair: remembered(*pair)), None) for pair in (sessions, sessions[::-1]))
    found = differences(one, other)
    is_same = not found and sum("Bearer secret&1" in line for line in one) > 6
    print("same     " if is_same else "DIFFERENT", "token of the other server", *[line[:400] for line in found[:16]], sep="\n  " if found else " ")
    return is_same


def main() -> int:
    if sys.argv[1:] == ["files"]:
        make_files()
        return 0
    serve()
    user, password = os.environ["COMPARE_USERS"].split(",")[0].split(":", 1)
    consoles = [os.environ["REFERENCE_CONSOLE"], os.environ["PORT_CONSOLE"]]
    change((FILES / "reset.sql").read_text(encoding="utf-8"))
    sessions = [types.SimpleNamespace(address=address, opener=sign_in(address, user, password), console=console)
                for address, console in zip(SERVERS.values(), consoles, strict=True)]
    snapshot()
    try:
        chosen = [step for step in steps() if not sys.argv[1:] or any(part in step[0].replace(" ", "_") for part in sys.argv[1:])]
        results = [compare(step, sessions) for step in chosen]
        if not sys.argv[1:] or "other_server" in sys.argv:
            results.append(other_server(sessions))
    finally:
        restore()
        forget()
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
