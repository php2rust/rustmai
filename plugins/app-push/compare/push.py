#!/usr/bin/env python3
"""Compares the endpoints of the apps, and the messages to them.

    UNIFIEDPUSH_SERVERS=http://172.18.0.1:1134 COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/app-push/compare/push.py

The variables are those of `compare/two_factor.py`. Both programs must also have
`UNIFIEDPUSH_SERVERS`. The script is the push server.
"""

import http.client
import http.server
import json
import os
import pathlib
import re
import sys
import threading
import time
import urllib.parse

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import restore, snapshot  # noqa: E402
from scenarios import FILES, change  # noqa: E402
from sign_in import forms, new_clients  # noqa: E402

SERVER = os.environ["UNIFIEDPUSH_SERVERS"]
STATUSES = {"/gone": 410, "/refused": 500}
KEPT = []  # The messages of one step.
ENDPOINTS, TEST = "/api/app-push/endpoints", "/api/app-push/test"


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        KEPT.append((self.path, body, *(self.headers.get(name) for name in ("Content-Type", "TTL", "Urgency"))))
        self.send_response(STATUSES.get(self.path, 200))
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *_):
        pass


def add(path, name="Phone"):
    return "POST", ENDPOINTS, {"endpoint": SERVER + path, "name": name}


STEPS = [
    ("nothing", "GET", ENDPOINTS, None),
    ("test without an endpoint", "POST", TEST, None),
    ("add", *add("/one", "  My <phone> ü  ")),
    ("add again", *add("/one", "x" * 120)),
    ("add without a name", "POST", ENDPOINTS, {"endpoint": f" {SERVER}/two "}),
    ("other server", "POST", ENDPOINTS, {"endpoint": "https://example.com/x"}),
    ("no server", "POST", ENDPOINTS, {"endpoint": "x"}),
    ("no body", "POST", ENDPOINTS, None),
    ("a list", "POST", ENDPOINTS, {"endpoint": ["x"]}),
    ("space", "POST", ENDPOINTS, {"endpoint": SERVER + "/a b"}),
    ("list", "GET", ENDPOINTS, None),
    ("test", "POST", TEST, None),
    ("change a record", "PATCH", "/api/timesheets/1", {"description": "x"}),
    ("copy a record", "PATCH", "/api/timesheets/1/duplicate", {}),
    ("stop a record", "PATCH", "/api/timesheets/2/stop", None),
    ("delete a record", "DELETE", "/api/timesheets/1", None),
    ("record of another user", "PATCH", "/api/timesheets/3", {"description": "x"}),
    ("no change", "GET", "/api/timesheets/1", None),
    ("add a wrong one", *add("/gone")),
    ("add a server with an error", *add("/refused")),
    ("test removes an endpoint", "POST", TEST, None),
    ("list after the test", "GET", ENDPOINTS, None),
    ("remove", "DELETE", ENDPOINTS, {"endpoint": SERVER + "/one"}),
    ("remove again", "DELETE", ENDPOINTS, {"endpoint": SERVER + "/one"}),
    ("remove with the address", "DELETE", f"{ENDPOINTS}?endpoint={urllib.parse.quote(SERVER + '/two')}", None),
    *((f"add number {number}", *add(f"/{number}")) for number in range(11)),
    ("the oldest is not there", "GET", ENDPOINTS, None),
]


def send(client, method, path, body):
    connection = http.client.HTTPConnection(client.address, timeout=30)
    cookies = "; ".join(f"{name}={value}" for name, value in client.cookies.items())
    text = None if body is None else json.dumps(body)
    connection.request(method, path, text, {"Cookie": cookies, "Content-Type": "application/json",
                                            "X-Requested-With": "Kimai"})
    response = connection.getresponse()
    text = response.read().decode()
    # The rows of the records are part of the cases in `compare/api`.
    return response.status, re.sub(r"\d{4}-\d\d-\d\dT[\d:]+[+-][\d:]+", "DATE", text) if "app-push" in path else ""


def main():
    port = int(SERVER.rsplit(":", 1)[1])
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    clients = new_clients()
    change(reset + "UPDATE kimai2_timesheet SET user = 1 WHERE id IN (1, 2);"
           "UPDATE kimai2_timesheet SET user = 2 WHERE id = 3;"
           "UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE id = 2;")
    snapshot()
    pages = [client.request("GET", "/en/login") for client in clients]
    for client, form in zip(clients, forms(clients, pages, "boss", accounts["boss"])):
        client.request("POST", "/en/login_check", form)
        for endpoint in json.loads(send(client, "GET", ENDPOINTS, None)[1]):
            send(client, "DELETE", ENDPOINTS, {"endpoint": endpoint["url"]})
    failed = sent = 0
    for name, method, path, body in STEPS:
        results = []
        for client in clients:
            restore()
            KEPT.clear()
            answer = send(client, method, path, body)
            # The message comes after the answer.
            time.sleep(0.4 if "timesheets" in path else 0)
            results.append((*answer, sorted(KEPT)))
            sent += len(KEPT)
        is_same = results[0] == results[1]
        failed += not is_same
        print("same     " if is_same else "DIFFERENT", name, *(results[:1] if is_same else results))
    restore()
    change(reset)
    return 1 if failed or not sent else 0


if __name__ == "__main__":
    sys.exit(main())
