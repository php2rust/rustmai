#!/usr/bin/env python3
"""Compares the requests to the calendar and to ntfy.

    REFERENCE_COMMAND='docker exec {variables} kimai bin/console' PORT_COMMAND='env {variables} target/debug/...' \\
        CALDAV_SYNC_URL=http://172.18.0.1:1137/cal/own/ DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/caldav-sync/compare/sync.py

The script is the calendar at `CALDAV_SYNC_URL` and also the server of ntfy.
Start both programs with the same variables `CALDAV_SYNC_...`. `{variables}`
stands for more of them in one command, each as `-e NAME=value` for `docker`
or `NAME=value`. The other variables are those of `compare/scenarios.py`.
"""

import http.server
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, SERVERS, change, sign_in  # noqa: E402

URL = os.environ["CALDAV_SYNC_URL"]
PATH = urllib.parse.urlsplit(URL).path
KEPT = []  # The requests of one step.
CALENDARS = {}  # The events by their names, for each calendar.
MODE = ["works"]
HEADERS = ("Authorization", "Content-Type", "Depth", "Title", "Tags", "Priority", "Icon")
STAMP = re.compile(r"(DTSTAMP:)\w+")
# The client of the port is the one without curl, which has its own words.
NO_SERVER = re.compile(r"Failed to connect to .*|fopen\(http.*Connection refused")
TABLES = ("kimai2_timesheet", "kimai2_tags", "kimai2_timesheet_tags")
NEW = 5000  # The id of the first new record.
RECORD = {"begin": "2026-04-01T09:00:00", "end": "2026-04-01T10:30:00", "project": 1, "activity": 1}
LONG = "Ä long; text, with \\ signs 日本語 " * 6 + "\r\nnext\nlast "
# The name of a case and its steps: a method, a path and a body, or the new state of the calendar.
CASES = [
    ("a new record", [("POST", "", {**RECORD, "description": LONG, "tags": "urgent,a;b"})]),
    ("a running record", [("POST", "", {**RECORD, "end": None}), ("PATCH", f"/{NEW}/stop", None)]),
    ("a record without a duration", [("POST", "", {**RECORD, "end": RECORD["begin"]})]),
    ("a changed record", [("PATCH", "/1", {"description": " \n ", "tags": "Website"}), ("PATCH", "/1", {"activity": 2})]),
    ("a copy", [("PATCH", "/2/duplicate", None), ("PATCH", "/2/restart", None)]),
    ("a deleted record", [("PATCH", "/1", {"tags": "remote"}), ("DELETE", "/1", None), ("DELETE", "/5", None)]),
    ("the same data again", [("PATCH", "/1", {}), ("PATCH", "/1/export", None)]),
    ("a refused change", [("PATCH", "/1", {"project": 999}), ("GET", "/1", None)]),
    ("a calendar that fails", ["fails", ("PATCH", "/1", {"tags": "a"}), ("PATCH", "/2", {"tags": "b"}), ("DELETE", "/3", None),
                               "works", ("PATCH", "/5", {"tags": "c"}), ("PATCH", "/5", {"tags": "d"})]),
    ("a calendar that refuses events", ["full", ("PATCH", "/1", {"tags": "a"}), ("PATCH", "/1", {"tags": "b"}), "works",
                                        ("PATCH", "/2", {"tags": "c"})]),
    ("a wrong password", ["closed", ("PATCH", "/1", {"tags": "a"}), "works", ("PATCH", "/1", {"tags": "b"})]),
    ("a calendar that cannot be made", ["fixed", ("PATCH", "/1", {"tags": "a"}), "works", ("PATCH", "/1", {"tags": "b"})]),
]
OTHER = {
    "kimai-1.ics": "BEGIN:VCALENDAR\nOLD\n", "kimai-99999.ics": "x", "own.ics": "x", "kimai-x.ics": "x", "kimai- 1.ics": "x",
}
FIRST = {"CALDAV_SYNC_USERS": "lead, nobody,,"}
# The name of a case, its variables, its state, the first events, and the arguments of each run.
COMMANDS = [
    ("no address", {"CALDAV_SYNC_URL": " "}, "works", None, [[]]),
    ("the first run and the next one", FIRST, "works", None, [["--dry-run"], [], [], ["--dry-run"]]),
    ("events of others", FIRST, "works", OTHER, [["--dry-run"], [], []]),
    ("all users", {}, "works", OTHER, [[], []]),
    ("without optional values", {**FIRST, "CALDAV_SYNC_KIMAI_URL": "", "CALDAV_SYNC_CALENDAR_COLOR": "", "CALDAV_SYNC_USERNAME": "",
                                 "CALDAV_SYNC_CALENDAR_NAME": "Zeit & <b>\"mehr\"</b>"}, "works", None, [[]]),
    ("a calendar that fails", FIRST, "fails", None, [[], ["--dry-run"]]),
    ("a wrong list", FIRST, "wrong", OTHER, [[]]),
    ("no server", {"CALDAV_SYNC_URL": "http://172.18.0.1:9/"}, "works", None, [[]]),
]
COLORS = """UPDATE kimai2_activities SET color = '#2196F3' WHERE id = 1;
UPDATE kimai2_activities SET color = NULL WHERE id = 2;
UPDATE kimai2_projects SET color = '#abc' WHERE id = 1;"""


def multistatus(parts):
    return ('<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">'
            + "".join(parts) + "</d:multistatus>")


def escaped(text):
    return text.replace("&", "&amp;").replace("<", "&lt;").replace("\r", "&#13;")


class Handler(http.server.BaseHTTPRequestHandler):
    def reply(self, status, body=""):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body.encode())))
        self.end_headers()
        self.wfile.write(body.encode())

    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        KEPT.append((self.command, self.path, body, *(self.headers.get(name) for name in HEADERS)))
        if not self.path.startswith(PATH):
            return self.reply(200, "{}")
        if MODE[0] in ("fails", "closed"):
            return self.reply(500 if MODE[0] == "fails" else 401, "<html><b>An</b>\n  error &amp; more</html>" + "x" * 400)
        name = urllib.parse.unquote(self.path.removeprefix(PATH))
        calendar = CALENDARS.get(PATH)
        if self.command == "MKCALENDAR":
            if MODE[0] == "fixed":
                return self.reply(403)
            CALENDARS[PATH] = {}
            return self.reply(201)
        if calendar is None:
            return self.reply(404)
        if self.command == "PROPFIND":
            return self.reply(207, multistatus([]))
        if self.command == "REPORT":
            if MODE[0] == "wrong":
                return self.reply(207, "<d:multistatus>")
            events = [f"<d:response><d:href>{PATH}{urllib.parse.quote(name)}</d:href><d:propstat><d:prop><c:calendar-data>"
                      f"{escaped(event)}</c:calendar-data></d:prop></d:propstat></d:response>" for name, event in calendar.items()]
            return self.reply(207, multistatus([*events, "<d:response><d:href>x</d:href></d:response>"]))
        if self.command == "PUT":
            if MODE[0] == "full":
                return self.reply(507)
            status = 204 if name in calendar else 201
            calendar[name] = body
            return self.reply(status)
        return self.reply(404 if calendar.pop(name, None) is None else 204)

    do_PROPFIND = do_REPORT = do_MKCALENDAR = do_PUT = do_DELETE = do_POST = answer

    def log_message(self, *_):
        pass


def kept():
    """The requests of the last step."""
    result = [tuple(STAMP.sub(r"\1NOW", part) if part else part for part in message) for message in KEPT]
    KEPT.clear()
    return result


def begin(mode, events):
    MODE[0] = mode
    CALENDARS.clear()
    if events is not None:
        CALENDARS[PATH] = dict(events)
    KEPT.clear()


def send(opener, address, step):
    """The status of one request, and the messages after it."""
    method, path, body = step
    data = None if body is None else json.dumps(body).encode()
    headers = {"X-Requested-With": "Kimai", "Content-Type": "application/json"}
    query = urllib.request.Request(f"{address}/api/timesheets{path}", data, headers, method=method)
    try:
        status = opener.open(query).status
    except urllib.error.HTTPError as error:
        status = error.code
    count = -1
    while count != len(KEPT):  # The messages come after the answer.
        count = len(KEPT)
        time.sleep(0.3)
    return status, kept()


def run(command, prefix, variables, arguments):
    """The exit code, the output and the messages of one command."""
    values = [part for name, value in variables.items() for part in (*prefix, f"{name}={value}")]
    words = [part for word in shlex.split(command) for part in (values if word == "{variables}" else [word])]
    result = subprocess.run([*words, "caldav-sync:sync", *arguments], capture_output=True, text=True)
    return result.returncode, NO_SERVER.sub("", result.stdout.rstrip()), kept()


def report(name, results):
    is_same = results[0] == results[1]
    print("same     " if is_same else "DIFFERENT", name, [step[0] for step in results[0]], sum(len(step[-1]) for step in results[0]))
    if not is_same or os.environ.get("SHOW"):
        for steps in zip(*results):
            if steps[0] != steps[1] or os.environ.get("SHOW"):
                print(*(json.dumps(step, ensure_ascii=False, indent=1) for step in steps), sep="\n")
    return is_same


def main():
    port = urllib.parse.urlsplit(URL).port
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    password = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))["boss"]
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset + COLORS)
    change("".join(f"DROP TABLE IF EXISTS compare_{table}; CREATE TABLE compare_{table} SELECT * FROM {table};" for table in TABLES))
    restore = ("SET FOREIGN_KEY_CHECKS = 0;" + "".join(f"DELETE FROM {table};" for table in TABLES)
               + "".join(f"INSERT INTO {table} SELECT * FROM compare_{table};" for table in TABLES)
               + f"ALTER TABLE kimai2_timesheet AUTO_INCREMENT = {NEW};")
    openers = [(address, sign_in(address, "boss", password)) for address in SERVERS.values()]
    same = []
    for name, steps in CASES:
        results = []
        for address, opener in openers:
            change(restore)
            begin("works", None)
            result = []
            for step in steps:
                if isinstance(step, str):
                    MODE[0] = step
                else:
                    result.append(send(opener, address, step))
            results.append(result)
        same.append(report(name, results))
    change(restore)
    commands = [(os.environ["REFERENCE_COMMAND"], ["-e"]), (os.environ["PORT_COMMAND"], [])]
    for name, variables, mode, events, runs in COMMANDS:
        results = []
        for command, prefix in commands:
            begin(mode, events)
            results.append([run(command, prefix, variables, arguments) for arguments in runs])
        same.append(report(name, results))
    change(restore + "".join(f"DROP TABLE compare_{table};" for table in TABLES) + reset)
    print(f"{sum(same)} of {len(same)} the same")
    return int(not all(same))


if __name__ == "__main__":
    sys.exit(main())
