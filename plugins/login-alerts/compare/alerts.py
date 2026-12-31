#!/usr/bin/env python3
"""Compares the messages after failed sign-ins.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/login-alerts/compare/alerts.py

The variables are those of `compare/two_factor.py`. The script is the server
with `ntfy` for both programs. Set `LOGIN_ALERTS_NTFY_URL` to port 1131 of this
computer for Kimai and to port 1132 for the port, with the topic `a topic`, the
token `secret` and the icon `https://example.com/i.png`.
"""

import http.server
import json
import os
import pathlib
import re
import sys
import threading
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

HEADERS = ["Content-Type", "Authorization", "Content-Length"]
ADDRESS = re.compile(r"\b\d+\.\d+\.\d+\.\d+\b")


def recorder(port):
    """A server that keeps each request."""
    kept = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            values = json.loads(body)
            address = values.get("ip", "")
            values["ip"] = ADDRESS.sub("ADDRESS", address)
            headers = [self.headers.get(name) for name in HEADERS[:2]]
            path = self.path.replace("Kimai", "SOFTWARE").replace("Rustmai", "SOFTWARE")
            kept.append((path, headers, list(values.items())))
            self.send_response(200)
            self.end_headers()

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return kept


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8") + (
        "UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL WHERE username = 'worker';")
    change(reset)
    kept = [recorder(1131), recorder(1132)]
    comparison = TwoFactorComparison()

    steps = [("nobody", "x", 1), ("worker", "wrong", 6), ("Wörker <b>", "x", 1), ("", "x", 1)]
    for user, password, count in steps:
        flow = Flow(comparison, f"user {user}", {user: password}, user)
        for number in range(count):
            flow.sign_in()
            flow.get("/en/login", f"form {number}")
    flow = Flow(comparison, "code", accounts, "worker")
    flow.use_new_secret()
    flow.sign_in()
    for number in range(2):
        flow.send(f"wrong code {number}", "000000")
    time.sleep(1)
    change(reset)

    expected, actual = kept
    is_same = expected == actual and expected
    print(f"{len(expected)} messages of Kimai, {len(actual)} messages of the port:",
          "the same" if is_same else "DIFFERENT")
    if not is_same or os.environ.get("SHOW"):
        for name, messages in [("Kimai", expected), ("port", actual)]:
            for message in messages:
                print(name, *message)
    return comparison.report() or (0 if is_same else 1)


if __name__ == "__main__":
    sys.exit(main())
