#!/usr/bin/env python3
"""Compares the news about changed time records.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/auto-refresh/compare/stream.py

The variables are those of `compare/two_factor.py`. The script reads the news
for some seconds, and it changes records of two users during this time.
"""

import http.client
import json
import os
import pathlib
import re
import sys
import threading
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import restore, snapshot  # noqa: E402
from scenarios import FILES, change  # noqa: E402
from sign_in import IGNORED_HEADERS, forms, mask, new_clients  # noqa: E402

EVENTS = "/en/auto-refresh/events"
SECONDS = 9
STEPS = [
    ("PATCH", "/api/timesheets/1", {"description": "x"}),
    ("PATCH", "/api/timesheets/1/duplicate", {}),
    ("DELETE", "/api/timesheets/1", None),
]


def request(client, method, path, body=None):
    connection = http.client.HTTPConnection(client.address, timeout=SECONDS + 5)
    cookies = "; ".join(f"{name}={value}" for name, value in client.cookies.items())
    text = None if body is None else json.dumps(body)
    connection.request(method, path, text, {"Cookie": cookies, "Content-Type": "application/json",
                                            "X-Requested-With": "Kimai"})
    return connection, connection.getresponse()


def news(client, changes):
    """The headers and the lines that come in some seconds."""
    connection, response = request(client, "GET", EVENTS)
    # `X-Accel-Buffering` is for the web server in front of the program. The port
    # is also the web server, and it does not send the header.
    ignored = IGNORED_HEADERS | {"expires", "x-accel-buffering"}
    headers = sorted(f"{name.lower()}: {mask(value, client)}" for name, value in response.getheaders()
                     if name.lower() not in ignored)
    lines = []

    def read():
        try:
            while line := response.readline():
                line = re.sub(r"data: [\d.]+-\d+", "data: NUMBER", line.decode().strip())
                lines.append(mask(line, client))
        except (OSError, ValueError, AttributeError, http.client.HTTPException):
            pass

    thread = threading.Thread(target=read, daemon=True)
    thread.start()
    statuses = []
    for change_ in changes:
        time.sleep(1.5)
        other, answer = request(client, *change_)
        statuses.append(answer.status)
        other.close()
    time.sleep(SECONDS - 1.5 * len(changes))
    connection.sock and connection.sock.close()
    # A line without news depends on the exact time.
    return response.status, headers, statuses, [line for line in lines if line != ": ping" and line]


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    failed = 0
    for user, owner, changes in [
        ("boss", 1, STEPS), ("boss", 2, STEPS[:1]), ("worker", 2, STEPS[:1]), ("worker", 2, []), (None, 1, []),
    ]:
        clients = new_clients()
        change(reset + f"UPDATE kimai2_timesheet SET user = {owner} WHERE id = 1;")
        snapshot()
        if user:
            pages = [client.request("GET", "/en/login") for client in clients]
            for client, form in zip(clients, forms(clients, pages, user, accounts[user])):
                client.request("POST", "/en/login_check", form)
        results = []
        for client in clients:
            results.append(news(client, changes))
            restore()
        is_same = results[0] == results[1]
        failed += not is_same
        print("same     " if is_same else "DIFFERENT", user, len(changes), *(results[:1] if is_same else results))
    change(reset)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
