#!/usr/bin/env python3
"""Compares the requests to the calendar.

    CALENDAR_URL=http://172.18.0.1:1139/dav DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/remote-work/compare/caldav.py

The script is the calendar at `CALENDAR_URL`, so both programs must reach it.
Each case changes days as a browser does. The other variables are those of
`compare/scenarios.py`. Use only a test database.
"""

import html
import http.server
import json
import os
import pathlib
import re
import sys
import threading
import urllib.error
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, SERVERS, change, sign_in  # noqa: E402

URL = os.environ["CALENDAR_URL"]
KEPT = []  # The requests of one case.
STATUS = {"PUT": 201, "DELETE": 204}
HEADERS = ("Authorization", "Content-Type", "Accept")
# The time of an event, and the number that the plugin makes from it.
TIMES = re.compile(r"(DTSTAMP:|SEQUENCE:)\w+")
PAGE = "/en/remote-work/?date=2026-01-01"
CREATE = "/en/remote-work/create/{}/2/2026-06-01"
BATCH_TOKEN = "multi_update_table[_token]"
BATCH = "/en/remote-work/2026-01-01/2/batch-{}"


def new_day(kind="homeoffice", **fields):
    values = {"date": "6/1/2026", "end": "", "halfDay": "0", "comment": "", **fields}
    return CREATE.format(kind), {f"remote_work_form[{name}]": value for name, value in values.items()}


def batch(action, ids):
    address = BATCH.format(action)
    return address, {"multi_update_table[entities]": ids, BATCH_TOKEN: "{token}"}


def sync(month, user=2):
    return f"/en/remote-work/sync/2026/{month}/{user}", {"_token": "{token}"}


LONG = "Ä long; text, with \\ signs 日本語 " * 7
NO_APPROVAL = {"approval_required": "0"}
# The name of a case, the user, the changed settings, the status of the calendar and the requests.
CASES = [
    ("a new day", "worker", NO_APPROVAL, {}, [new_day(comment=LONG)]),
    ("more days", "worker", NO_APPROVAL, {}, [new_day("business_trip", end="6/9/2026", halfDay="1")]),
    ("a new day that waits for an approval", "worker", {}, {}, [new_day()]),
    ("approve and reject", "boss", {}, {}, [batch("approve", "905,906"), batch("reject", "905,904")]),
    ("delete", "boss", {}, {}, [batch("delete", "902,905"), ("/en/remote-work/delete/903", None)]),
    ("another comment", "boss", {}, {}, [("/en/remote-work/edit/902", {"remote_work_form[comment]": "x;y"}),
                                         ("/en/remote-work/edit/905", {"remote_work_form[comment]": "x"})]),
    ("a month", "boss", {}, {}, [sync(3), sync(12), sync(7), sync(2, 1)]),
    ("a calendar that fails", "boss", {}, {"PUT": 500, "DELETE": 403}, [sync(3), ("/en/remote-work/delete/902", None)]),
    ("other answers", "boss", {}, {"PUT": 200, "DELETE": 404}, [sync(3), ("/en/remote-work/delete/902", None)]),
    ("an address for one calendar", "boss", {"caldav_url": URL + "/ä b/", "caldav_username": "", "caldav_password": "a:b"}, {}, [sync(3)]),
    ("no server", "boss", {"caldav_url": "http://172.18.0.1:9/"}, {}, [sync(3), ("/en/remote-work/delete/902", None)]),
    ("no address", "boss", {"caldav_url": ""}, {}, [sync(3), ("/en/remote-work/delete/902", None)]),
    ("the calendar is off", "boss", {"caldav_enabled": "0"}, {}, [batch("approve", "905")]),
]


class Handler(http.server.BaseHTTPRequestHandler):
    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        KEPT.append((self.command, self.path, TIMES.sub(r"\1NOW", body), *(self.headers.get(name) for name in HEADERS)))
        self.send_response(STATUS[self.command])
        self.send_header("Content-Length", "0")
        self.end_headers()

    do_PUT = do_DELETE = do_POST = answer

    def log_message(self, *_):
        pass


def settings(changes):
    values = {"approval_required": "1", "caldav_enabled": "1", "caldav_url": URL + "/{username}", "caldav_username": "me",
              "caldav_password": "sécret"} | changes
    rows = ", ".join(f"('remote_work.{name}', '{value}')" for name, value in values.items())
    return f"DELETE FROM kimai2_configuration WHERE name LIKE 'remote%work.%'; INSERT INTO kimai2_configuration (name, value) VALUES {rows};"


def send(opener, address, step):
    path, fields = step
    name = next((name for name, value in (fields or {}).items() if value == "{token}"), None)
    if name:
        user = re.search(r"/(\d+)(?:/batch-\w+)?$", path)[1]
        page = opener.open(f"{address}{PAGE}&user={user}").read().decode()
        place = max(page.find("/remote-work/sync/"), 0) if name == "_token" else 0
        token = re.compile(rf'name="{re.escape(name)}" value="([^"]+)"').search(page, place)
        token = token or re.search(rf'name="{re.escape(name)}"[^>]* value="([^"]+)"', page)
        fields = fields | {name: html.unescape(token[1]) if token else "x"}
    data = None if fields is None else urllib.parse.urlencode(fields).encode()
    try:
        answer = opener.open(urllib.request.Request(address + path, data))
    except urllib.error.HTTPError as error:
        answer = error
    answer.read()
    # The next page has the message of the change.
    messages = re.findall(r"(?:ALERT|alert)[^\n]*", opener.open(address + PAGE).read().decode())
    return answer.status, answer.headers.get("Location"), messages


def main():
    server = http.server.ThreadingHTTPServer(("0.0.0.0", urllib.parse.urlsplit(URL).port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    passwords = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    rows = (HERE.parent / "forms" / "forms.sql").read_text(encoding="utf-8")
    change(reset)
    openers = {(address, user): sign_in(address, user, passwords[user]) for address in SERVERS.values() for user in ("worker", "boss")}
    same = 0
    for name, user, changes, statuses, steps in CASES:
        results = []
        for address in SERVERS.values():
            change(reset + rows + settings(changes))
            STATUS.update({"PUT": 201, "DELETE": 204} | statuses)
            KEPT.clear()
            answers = [send(openers[address, user], address, step) for step in steps]
            results.append([*answers, *KEPT])
        is_same = results[0] == results[1]
        same += is_same
        print("same     " if is_same else "DIFFERENT", name, [answer[0] for answer in results[0][: len(steps)]], len(results[0]) - len(steps))
        if not is_same or os.environ.get("SHOW"):
            for lines in results:
                print(json.dumps(lines, ensure_ascii=False, indent=1))
    change(reset + "DELETE FROM kimai2_remote_work; DELETE FROM kimai2_configuration WHERE name LIKE 'remote%work.%';")
    print(f"{same} of {len(CASES)} the same")
    return int(same != len(CASES))


if __name__ == "__main__":
    sys.exit(main())
