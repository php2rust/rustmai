#!/usr/bin/env python3
"""Compares the connection with Google, the settings and the import.

    COMPARE_USERS=worker:password,lead:password,boss:password GOOGLE_FILES=/tmp/google GOOGLE_ADDRESS=172.18.0.1 \\
        MORE_TABLES=kimai2_google_calendar_accounts,kimai2_google_calendar_links \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' python3 plugins/google-calendar/compare/google.py [STEP ...]

The script is the server of Google at port 443 of `GOOGLE_ADDRESS`. Put the
names of `HOSTS` with this address in the file `/etc/hosts` of both computers.
`python3 plugins/google-calendar/compare/google.py files` makes the
certificates in the new directory `GOOGLE_FILES`. Both programs must trust
`ca.crt` there: copy it to `/usr/local/share/ca-certificates/` of Kimai and
run `update-ca-certificates`, and give the port `SSL_CERT_FILE`. Both need the
same `APP_SECRET`. Each step begins with the same database, and the script
compares the pages, the requests to Google and the rows. See `compare/forms.py`
for the other variables. Use only a test database.
"""

import datetime
import http.server
import json
import os
import pathlib
import re
import ssl
import subprocess
import sys
import threading
import types
import urllib.parse

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import ROWS, forget, request, restore, snapshot  # noqa: E402
from scenarios import FILES, SERVERS, change, differences, plain, sign_in, sql  # noqa: E402

DIRECTORY = pathlib.Path(os.environ["GOOGLE_FILES"])
HOSTS = ["oauth2.googleapis.com", "openidconnect.googleapis.com", "www.googleapis.com", "tasks.googleapis.com"]
PAGE, CALLBACK = "/en/google-calendar", "/google-calendar/oauth/callback"
REVIEW = f"{PAGE}/review?from=2026-03-02&to=2026-03-15"
FORM = "google_calendar_settings_form"
SETTINGS = """
INSERT INTO kimai2_configuration (name, value) VALUES
  ('google_calendar.client_id', ' client&1 '), ('google_calendar.client_secret', 'secret');
UPDATE kimai2_projects SET number = 'P-1' WHERE id = 1;
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES
  (901, 1, 'Website Å', 1, 0, 0, 1, 1), (902, 2, 'Website shop', 1, 0, 0, 1, 1);
INSERT INTO kimai2_activities (id, project_id, name, number, visible, budget, time_budget, billable) VALUES
  (901, 902, 'Code review', 'R/1', 1, 0, 0, 1), (902, NULL, 'Support (all)', NULL, 1, 0, 0, 1);
"""
# A token without a prefix is a plain text.
ACCOUNT = """
INSERT INTO kimai2_google_calendar_accounts
  (id, user_id, google_email, access_token, refresh_token, token_expires_at, calendar_id, sync_tasks, mapping_rules) VALUES
  (901, 2, 'worker@example.com', 'plain-access', 'plain refresh', '2099-01-01 00:00:00', 'primary', 1,
   '# Daily => Website\\r\\nDaily=> Website / Programming\\nABC => /  Meeting \\n => x\\nlunch => \\nplan => p-1/none\\nplanning => 東京 OFFICE / meeting');
"""
CALENDARS = {"items": [
    {"id": "worker@example.com", "summary": "Own <b>", "primary": True},
    {"id": "team/1@group.example.com", "summary": "Team", "summaryOverride": "Our team"},
    {"id": "other@example.com"}, {"id": "same@example.com", "summary": "Our team"},
]}


def event(name: str, title: str | None = None, begin: str = "2026-03-03T10:00:00+01:00", end: str = "2026-03-03T11:30:00+01:00", **more) -> dict:
    title = {} if title is None else {"summary": title}
    return {"id": name, "status": "confirmed", **title, "start": {"dateTime": begin}, "end": {"dateTime": end}, **more}


SELF = {"email": "worker@example.com", "self": True}
EVENTS = [
    event("title", "Work on the WEBSITE: programming"),
    event("longest", "Website shop, code review"),
    event("number", "[p-1] Support (all)", "2026-03-02T23:30:00Z", "2026-03-03T00:30:00Z"),
    event("letters", "Websites and programmings"),
    event("near", "Website Å Design"),
    event("description", "Talk", description="About<br>the <b>Website</b></p>&amp; programming&nbsp;<li>one</li>"),
    event("daily", "  Daily  "), event("plan", "plan"), event("planning", "Planning <i>"), event("ABC", "ABC, abc"),
    event("no title"), event("blank", "  "), event("zero", "0"),
    event("no end", "Website", "2026-03-05T10:00:00Z", "2026-03-05T10:00:00Z"),
    event("future", "Website programming", "2098-03-05T10:00:00Z", "2098-03-05T11:00:00Z"),
    event("free", "Free Website", transparency="transparent"),
    event("cancelled", "Cancelled") | {"status": "cancelled"},
    {"id": "all day", "summary": "All day", "start": {"date": "2026-03-04"}, "end": {"date": "2026-03-05"}},
    event("office", "Office", eventType="workingLocation"), event("focus", "Focus", eventType="focusTime"),
    event("declined", "Declined", attendees=[SELF | {"responseStatus": "declined"}, {"email": "a@example.com"}]),
    event("meeting", "Website 東京 Office", attendees=[{"email": "a@example.com"}, SELF | {"responseStatus": "accepted"}]),
    event("room", "Room", attendees=[SELF, {"email": "room@example.com", "resource": True}]),
    event("long", "Long " + "é" * 300),
]
TASKS = [
    {"id": "1", "title": "Website task", "status": "completed", "completed": "2026-03-04T12:00:00.000Z", "notes": " programming "},
    {"id": "2", "title": "", "status": "completed", "completed": "2026-03-01T12:10:20.000Z"},
    {"id": "3", "title": "Open", "status": "needsAction"},
    {"id": "4", "title": "Deleted", "status": "completed", "completed": "2026-03-04T12:00:00.000Z", "deleted": True},
    {"id": "title", "title": "Same id", "status": "completed", "completed": "2026-03-04T12:00:00.000Z"},
]
TOKEN = {"access_token": "new-access", "refresh_token": "new refresh", "expires_in": 3599, "token_type": "Bearer"}
ANSWERS = {
    "/token": TOKEN, "/revoke": {}, "/v1/userinfo": {"email": "worker@example.com"},
    "/calendar/v3/users/me/calendarList": CALENDARS, "/calendar/v3/calendars/primary/events": {"items": EVENTS},
    "/tasks/v1/users/@me/lists": {"items": [{"id": "A b"}, {"id": "empty"}]},
    "/tasks/v1/lists/A%20b/tasks": {"items": TASKS}, "/tasks/v1/lists/empty/tasks": {},
}
DENIED = (401, {"error": {"code": 401, "message": "Invalid <Credentials>"}})
GRANT = (400, {"error": "invalid_grant", "error_description": "Token has been revoked."})
EXPIRED = "UPDATE kimai2_google_calendar_accounts SET token_expires_at = '2020-01-01';"
LINKS = """
INSERT INTO kimai2_google_calendar_links (id, account_id, timesheet_id, source_type, source_id, title, created_at) VALUES
  (901, 901, 1, 'event', 'title', 'Known <b>', '2026-03-01 10:00:00'), (902, 901, NULL, 'event', 'longest', 'Deleted', '2026-03-02 10:00:00'),
  (903, 901, 2, 'task', '1', NULL, '2026-03-03 10:00:00'), (904, 901, 3, 'event', 'other', 'Other', '2026-03-04 10:00:00');
"""


class Google(http.server.BaseHTTPRequestHandler):
    """Answers as the servers of Google, and keeps the requests."""

    answers: dict = {}
    requests: list = []

    def answer(self, body: str = "") -> None:
        path, _, query = self.path.partition("?")
        names = ("Authorization", "Content-Type")
        headers = [f"{name}: {self.headers[name]}" for name in names if self.headers[name]]
        self.requests.append(" ".join([self.command, self.headers["Host"], path, query, *headers, body]))
        answer = self.answers.get(path, (404, {"error": {"message": "not found"}}))
        if isinstance(answer, list):
            # The pages of a list; the token is the number of the next one.
            answer = answer[int(urllib.parse.parse_qs(query).get("pageToken", ["0"])[0])]
        status, data = answer if isinstance(answer, tuple) else (200, answer)
        content = (data if isinstance(data, str) else json.dumps(data)).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=UTF-8")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def do_GET(self) -> None:
        self.answer()

    def do_POST(self) -> None:
        self.answer(self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode())

    def log_message(self, *_) -> None:
        pass


def make_files() -> None:
    """The certificates of an authority and of the server."""
    def openssl(*arguments, content=None):
        return subprocess.run(["openssl", *map(str, arguments)], input=content, check=True, capture_output=True).stdout

    DIRECTORY.mkdir()
    ca, key = DIRECTORY / "ca.crt", DIRECTORY / "ca.key"
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", ca, "-days", 30, "-subj", "/CN=Compare Google CA")
    question = openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", DIRECTORY / "server.key", "-subj", "/CN=google")
    names = ",".join(f"DNS:{host}" for host in HOSTS)
    (DIRECTORY / "names").write_text(f"subjectAltName={names}\nbasicConstraints=CA:FALSE\n", encoding="utf-8")
    openssl("x509", "-req", "-CA", ca, "-CAkey", key, "-out", DIRECTORY / "server.crt", "-days", 30, "-extfile", DIRECTORY / "names", content=question)


def serve() -> None:
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(DIRECTORY / "server.crt", DIRECTORY / "server.key")
    server = http.server.ThreadingHTTPServer((os.environ["GOOGLE_ADDRESS"], 443), Google)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def left(time: re.Match) -> str:
    """The minutes to a time of the next days."""
    seconds = (datetime.datetime.fromisoformat(f"{time[0]}+00:00") - datetime.datetime.now(datetime.UTC)).total_seconds()
    return f"{round(seconds / 60)} minutes" if 60 < seconds < 86400 else time[0]


def neutral(session, text: str) -> str:
    """A text without the address of the server and without random values."""
    text = re.sub(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d", left, text)
    port = urllib.parse.urlsplit(session.address).port
    text = re.sub(rf"(127\.0\.0\.1(?::|%3A)){port}", r"\1PORT", text)
    return re.sub(r"state=[0-9a-f]{32}", "state=STATE", re.sub(r"enc1:[\w+/=]+", "enc1", text))


def fetch(session, path: str, fields=None) -> list[str]:
    """An answer as lines of text, with the page after a redirect."""
    status, target, page = request(session, path, fields, {})
    lines = [f"status {status} {neutral(session, target)}"]
    if target.startswith("/"):
        return lines + fetch(session, target)
    return lines + (plain(neutral(session, page)) if status == 200 else [])


def token(session, path: str, name: str) -> str:
    """The token of a form on a page."""
    page = request(session, path, None, {})[2]
    found = re.search(rf'name="{re.escape(name)}"[^>]*value="([^"]+)"', page)
    return found[1] if found else ""


def connect(session, **query) -> list[str]:
    """Starts the connection, and comes back with this query."""
    status, target, _ = request(session, f"{PAGE}/connect", None, {})
    state = urllib.parse.parse_qs(urllib.parse.urlsplit(target).query).get("state", [""])[0]
    lines = [f"status {status} {neutral(session, target)}"]
    query = urllib.parse.urlencode({"state": state, **query})
    return lines + fetch(session, f"{CALLBACK}?{query}")


def disconnect(session, **fields) -> list[str]:
    fields = {"_token": token(session, PAGE, "_token"), **fields}
    return fetch(session, f"{PAGE}/disconnect", list(fields.items()))


def settings(session, **changes) -> list[str]:
    """Sends the form of the settings; `None` leaves a field out."""
    fields = {"calendarId": "other@example.com", "mappingRules": " A => B\r\n", "syncEvents": "1", "taskDuration": "45", **changes}
    fields["_token"] = token(session, PAGE, f"{FORM}[_token]")
    return fetch(session, PAGE, [(f"{FORM}[{name}]", value) for name, value in fields.items() if value is not None])


def register(session, rows: dict, path: str = REVIEW, **more) -> list[str]:
    """Sends the rows of the review."""
    fields = [("_token", more.get("token", token(session, path, "_token")))]
    for key, row in rows.items():
        values = {"selected": "1", "begin": "2026-03-03T09:00", "end": "2026-03-03T10:30", "project": "1", "activity": "1", "description": "Text", **row}
        fields += [(f"rows[{key}][{name}]", value) for name, value in values.items() if value is not None]
    return fetch(session, path, fields)


def steps() -> list[tuple]:
    """The name, the user, the change of the database, the other answers of Google and the action of each step."""
    lists, events = "/calendar/v3/users/me/calendarList", "/calendar/v3/calendars/primary/events"
    base, own = SETTINGS, SETTINGS + ACCOUNT
    page = lambda s: fetch(s, PAGE)
    review = lambda s: fetch(s, REVIEW)
    code = lambda s: connect(s, code="the code&")
    result = [
        ("not configured", "worker", "", {}, page), ("not configured, administrator", "boss", "", {}, page),
        ("connect without settings", "worker", "", {}, lambda s: fetch(s, f"{PAGE}/connect")),
        ("configured", "worker", base, {}, page), ("configured, administrator", "boss", base, {}, page),
        ("German page", "worker", own, {}, lambda s: fetch(s, "/de/google-calendar")),
        ("Portuguese page", "boss", own + "UPDATE kimai2_google_calendar_accounts SET user_id = 1;", {}, lambda s: fetch(s, "/pt_BR/google-calendar")),
        ("system settings", "boss", base, {}, lambda s: fetch(s, "/en/admin/system-config/edit/google_calendar")),
        ("connect", "worker", base, {}, code),
        ("connect again", "worker", own, {}, code),
        ("connect from another language", "worker", base, {}, lambda s: fetch(s, "/pt_BR/google-calendar/connect")[:1] + fetch(s, f"{CALLBACK}?state=x&code=y")),
        ("connect without a state", "worker", base, {}, lambda s: connect(s, state="", code="1")),
        ("callback without a start", "worker", base, {}, lambda s: fetch(s, f"{CALLBACK}?state=&code=1")),
        ("connect, refused", "worker", base, {}, lambda s: connect(s, error="access_denied<")),
        ("connect, no code", "worker", base, {}, connect),
        ("connect, no refresh token", "worker", base, {"/token": {"access_token": "a"}}, code),
        ("connect, no access token", "worker", base, {"/token": {"refresh_token": "a"}}, code),
        ("connect, wrong code", "worker", base, {"/token": GRANT}, code),
        ("connect, short error", "worker", base, {"/token": (400, {"error": "invalid_client"})}, code),
        ("connect, no JSON", "worker", base, {"/token": "<p>no</p>"}, code),
        ("connect, no address", "worker", base, {"/v1/userinfo": (500, {}), "/token": TOKEN | {"expires_in": None}}, code),
        ("disconnect", "worker", own, {}, disconnect),
        ("disconnect, server error", "worker", own, {"/revoke": (500, "")}, disconnect),
        ("disconnect with a wrong token", "worker", own, {}, lambda s: disconnect(s, _token="wrong")),
        ("disconnect without an account", "lead", own, {}, lambda s: disconnect(s)),
        ("page", "worker", own + LINKS, {}, page),
        ("page with a period", "worker", own, {}, lambda s: fetch(s, f"{PAGE}?from=2026-02-31&to=x")),
        ("page with an own calendar", "worker", own + "UPDATE kimai2_google_calendar_accounts SET calendar_id = 'gone@example.com';", {lists: {}}, page),
        ("page with two lists", "worker", own, {lists: [{**CALENDARS, "nextPageToken": "1"}, {"items": [{"id": "last", "summary": "Last"}]}]}, page),
        ("page with a new token", "worker", own + EXPIRED, {}, page),
        ("page with a lost account", "worker", own, {lists: DENIED}, page),
        ("page with a lost refresh token", "worker", own + EXPIRED, {"/token": GRANT}, page),
        ("page with an error", "worker", own, {lists: (403, {"error": {"message": "Quota"}})}, page),
        ("page with another error", "worker", own, {lists: (500, {"a": 1})}, page),
        ("page with an empty answer", "worker", own, {lists: ""}, page),
        ("page with an unreadable token", "worker", own + "UPDATE kimai2_google_calendar_accounts SET refresh_token = 'enc1:AAAA', token_expires_at = NULL;", {}, page),
        ("settings", "worker", own, {}, settings),
        ("all settings", "worker", own, {}, lambda s: settings(s, skipDeclined="1", skipFree="1", syncTasks="1", mappingRules="", calendarId="primary")),
        ("settings, unknown calendar", "worker", own, {}, lambda s: settings(s, calendarId="other")),
        ("settings, long task", "worker", own, {}, lambda s: settings(s, taskDuration="1441")),
        ("settings, no task", "worker", own, {}, lambda s: settings(s, taskDuration="0")),
        ("settings, no number", "worker", own, {}, lambda s: settings(s, taskDuration="a")),
        ("settings, empty", "worker", own, {}, lambda s: settings(s, taskDuration="", syncEvents=None)),
        ("review without an account", "worker", base, {}, review),
        ("review", "worker", own, {}, review), ("review with links", "worker", own + LINKS, {}, review),
        ("review of a team leader", "lead", own + "UPDATE kimai2_google_calendar_accounts SET user_id = 3;", {}, review),
        ("review in another zone", "worker", own + "REPLACE INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timezone', 'Asia/Tokyo');", {}, review),
        ("review with other settings", "worker", own + "UPDATE kimai2_google_calendar_accounts SET skip_declined = 0, skip_free = 1, task_duration = 90, mapping_rules = NULL;", {}, review),
        ("review of tasks", "worker", own + "UPDATE kimai2_google_calendar_accounts SET sync_events = 0;", {}, review),
        ("review of nothing", "worker", own, {events: {}, "/tasks/v1/users/@me/lists": {}}, review),
        ("review of two lists", "worker", own, {events: [{"items": EVENTS[:2], "nextPageToken": "1"}, {"items": EVENTS[2:4]}]}, review),
        ("review of a lost account", "worker", own, {events: DENIED}, review),
        ("review with an error", "worker", own, {"/tasks/v1/lists/empty/tasks": (403, {"error": {"message": "No tasks"}})}, review),
        ("review in German", "worker", own, {}, lambda s: fetch(s, REVIEW.replace("en", "de", 1))),
        ("review of a period from its end", "worker", own, {}, lambda s: fetch(s, f"{PAGE}/review?from=2026-03-02&to=2026-03-01")),
        ("review of a long period", "worker", own, {}, lambda s: fetch(s, f"{PAGE}/review?from=2026-03-02&to=2026-05-03")),
        ("review of the longest period", "worker", own, {}, lambda s: fetch(s, f"{PAGE}/review?from=2026-03-02&to=2026-05-02")),
        ("review of this week", "worker", own, {}, lambda s: fetch(s, f"{PAGE}/review")),
    ]
    rows = {
        "one row": {"event:title": {}}, "no row": {}, "a row that is not selected": {"event:title": {"selected": None}},
        "an unknown row": {"event:no": {}}, "no description": {"event:title": {"description": "  "}, "task:1": {"description": None}},
        "the old times": {"event:title": {"begin": "", "end": "x"}, "event:number": {"begin": None, "end": None}},
        "no project": {"event:title": {"project": ""}}, "no activity": {"event:title": {"activity": ""}},
        "another activity": {"event:title": {"activity": "901"}}, "a hidden project": {"event:title": {"project": "3"}},
        "a wrong period": {"event:title": {"end": "2026-03-03T09:00"}},
        "a good and a wrong row": {"event:title": {}, "task:title": {}, "event:longest": {"project": ""}, "event:long": {"project": "902", "activity": "901"}},
        "a long description": {"event:title": {"description": "x" * 70_000}},
        "a time in the future": {"event:title": {"begin": "2098-03-03T09:00", "end": "2098-03-03T10:00"}},
    }
    result += [(f"register {name}", "worker", own, {}, lambda s, row=row: register(s, row)) for name, row in rows.items()]
    overlap = "INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rules.allow_overlapping_records', '0');"
    both = {"event:title": {}, "event:daily": {}}
    result += [
        ("register known rows", "worker", own + LINKS, {}, lambda s: register(s, {"event:title": {}, "event:longest": {}})),
        ("register records at the same time", "worker", own + overlap, {}, lambda s: register(s, both)),
        ("register with a wrong token", "worker", own, {}, lambda s: register(s, both, token="wrong")),
        ("register in German", "worker", own, {}, lambda s: register(s, {"event:title": {"project": ""}}, REVIEW.replace("en", "de", 1))),
    ]
    return result


def compare(step: tuple, sessions: list) -> bool:
    """Does one step at both servers."""
    name, _, database, answers, action = step
    Google.answers = {**ANSWERS, **answers}
    results = []
    for session in sessions:
        restore()
        change(database)
        # The first page shows the messages of the last step.
        Google.requests = []
        lines = action(session)
        seen = [neutral(session, line) for line in Google.requests]
        results.append(lines + seen + neutral(session, sql(ROWS)).splitlines())
    lines = differences(*results)
    print("DIFFERENT" if lines else "same     ", name, results[0][0], len(results[0]), len(Google.requests))
    print(*(f"  {line[:300]}\n" for line in lines[: int(os.environ.get("LINES_SHOWN", "14"))]), sep="", end="")
    if os.environ.get("SHOW"):
        print(*(f"    {line[:200]}\n" for line in results[0]), sep="", end="")
    return not lines


def other_server(sessions: list) -> bool:
    """A token that one server stores is good for the other one."""
    results = []
    for first, second in (sessions, sessions[::-1]):
        restore()
        change(SETTINGS)
        Google.answers = ANSWERS
        connect(first, code="1")
        Google.requests = []
        lines = fetch(second, REVIEW)
        results.append(lines[:1] + [neutral(second, line) for line in Google.requests])
    is_same = results[0] == results[1] and "Bearer new-access" in results[0][-1]
    print("same     " if is_same else "DIFFERENT", "token of the other server", results[0][0], len(results[0]))
    return is_same


def main() -> int:
    if sys.argv[1:] == ["files"]:
        make_files()
        return 0
    serve()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    tables = "DELETE FROM kimai2_google_calendar_links; DELETE FROM kimai2_google_calendar_accounts;"
    change(tables + reset)
    sessions = {user: [types.SimpleNamespace(address=address, opener=sign_in(address, user, password)) for address in SERVERS.values()]
                for user, password in accounts.items()}
    snapshot()
    try:
        chosen = [step for step in steps() if not sys.argv[1:] or any(part in step[0].replace(" ", "_") for part in sys.argv[1:])]
        results = [compare(step, sessions[step[1]]) for step in chosen]
        if not sys.argv[1:]:
            results.append(other_server(sessions["worker"]))
    finally:
        restore()
        forget()
        change(tables + reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
