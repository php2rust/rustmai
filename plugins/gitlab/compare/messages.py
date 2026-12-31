#!/usr/bin/env python3
"""Compares the messages to GitLab.

    PLUGIN_HOST=172.17.0.1 COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/gitlab/compare/messages.py

The variables are those of `compare/two_factor.py`. The script is the GitLab
server for both programs. `PLUGIN_HOST` is the address of the script for them.
"""

import http.client
import http.server
import json
import os
import pathlib
import sys
import threading

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import restore, snapshot  # noqa: E402
from scenarios import FILES, change  # noqa: E402
from sign_in import forms, new_clients  # noqa: E402

PORT = 1133
KEPT = []  # The messages of one step.


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        KEPT.append((self.path, self.headers.get("PRIVATE-TOKEN")))
        self.send_response(201)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"{}")

    def log_message(self, *_):
        pass


STEPS = [
    ("change", "PATCH", "/api/timesheets/1", {"description": "x"}),
    ("other project without an id", "PATCH", "/api/timesheets/2", {"description": "x"}),
    ("no issue", "PATCH", "/api/timesheets/3", {"description": "x"}),
    ("copy", "PATCH", "/api/timesheets/1/duplicate", {}),
    ("create", "POST", "/api/timesheets", {"begin": "2026-03-09T08:00:00", "end": "2026-03-09T09:30:00", "project": 1, "activity": 1}),
    ("delete", "DELETE", "/api/timesheets/1", None),
]


def main():
    host = os.environ.get("PLUGIN_HOST", "127.0.0.1")
    server = http.server.ThreadingHTTPServer(("0.0.0.0", PORT), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    start = (FILES / "reset.sql").read_text(encoding="utf-8") + f"""
        DELETE FROM kimai2_configuration WHERE name LIKE 'gitlab%';
        INSERT INTO kimai2_configuration (name, value) VALUES ('gitlab_private_token', 'a token'),
          ('gitlab_instance_base_url', 'http://{host}:{PORT}');
        INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'gitlab_project_id', '17', 1);
        UPDATE kimai2_timesheet SET project_id = 1, activity_id = 1, user = 1 WHERE id IN (1, 3);
        UPDATE kimai2_timesheet SET project_id = 2, user = 1 WHERE id = 2;
        INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES
          (1, 'gitlab_issue_id', '4', 1), (2, 'gitlab_issue_id', '4', 1);"""
    failed = 0
    sent = 0
    clients = new_clients()
    change(start)
    snapshot()
    pages = [client.request("GET", "/en/login") for client in clients]
    for client, form in zip(clients, forms(clients, pages, "boss", accounts["boss"])):
        client.request("POST", "/en/login_check", form)
    for name, method, path, body in STEPS:
        results = []
        for client in clients:
            restore()
            KEPT.clear()
            text = None if body is None else json.dumps(body)
            status = send(client, method, path, text)
            results.append((status, list(KEPT)))
            sent += len(KEPT)
        is_same = results[0] == results[1]
        failed += not is_same
        print("same     " if is_same else "DIFFERENT", name, *(results[:1] if is_same else results))
    restore()
    change(start.split("DELETE", 1)[0] + "DELETE FROM kimai2_configuration WHERE name LIKE 'gitlab%';")
    return 1 if failed or not sent else 0


def send(client, method, path, text):
    connection = http.client.HTTPConnection(client.address, timeout=30)
    cookies = "; ".join(f"{name}={value}" for name, value in client.cookies.items())
    connection.request(method, path, text, {"Cookie": cookies, "Content-Type": "application/json",
                                            "X-Requested-With": "Kimai"})
    return connection.getresponse().status


if __name__ == "__main__":
    sys.exit(main())
