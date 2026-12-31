#!/usr/bin/env python3
"""Compares the console command that sends the summary of a week.

    REFERENCE_COMMAND='docker exec {variables} kimai bin/console' PORT_COMMAND='env {variables} target/debug/...' \\
        NTFY_URL=http://172.18.0.1:1136 DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/weekly-targets/compare/notify.py

`{variables}` stands for the settings of the command, each as `-e NAME=value`
for `docker` or `NAME=value`. The script is the server of ntfy at the address
`NTFY_URL`.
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

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402

SERVER = os.environ["NTFY_URL"]
KEPT = []  # The messages of one case.
# The last line of a message has the time of now.
NOW = re.compile(r"(🕒 )[^\"\n]+")
SETTINGS = {
    "WEEKLY_TARGETS_NTFY_URL": SERVER + "/", "WEEKLY_TARGETS_NTFY_TOPIC": "own", "WEEKLY_TARGETS_NTFY_TOKEN": "tk_1",
    "WEEKLY_TARGETS_NTFY_ICON": "https://example.com/a.png", "WEEKLY_TARGETS_KIMAI_URL": "https://example.com/time//",
}
WEEK = ["--week", "2026-03-04"]
CASES = [
    ("print", {}, ["--user", "worker", *WEEK, "--dry-run"]),
    ("print in Italian", {}, ["--user", "lead", *WEEK, "--dry-run"]),
    ("send", SETTINGS, ["--user", "worker", *WEEK]),
    ("send with the other defaults", {"WEEKLY_TARGETS_NTFY_URL": SERVER}, ["--user", "boss", *WEEK]),
    ("last week", {}, ["--user", "worker", "--dry-run"]),
    ("the first week of a year", {}, ["--user", "worker", "--week", "2026-01-01", "--dry-run"]),
    ("a week without work", {}, ["--user", "worker", "--week", "2020-12-31", "--dry-run"]),
    ("the server refuses", {"WEEKLY_TARGETS_NTFY_URL": SERVER + "/refused"}, ["--user", "worker", *WEEK]),
    ("no address", {}, ["--user", "worker", *WEEK]),
    ("no user", {}, WEEK),
    ("an unknown user", {}, ["--user", "nobody"]),
    ("the address of a user", {}, ["--user", "worker@example.com", *WEEK, "--dry-run"]),
    ("a wrong week", {}, ["--user", "worker", "--week", "x"]),
    ("a day that does not exist", {}, ["--user", "worker", "--week", "2026-02-31", "--dry-run"]),
]


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
        KEPT.append((self.path, body, self.headers.get("Content-Type"), self.headers.get("Authorization")))
        answer = b'{"error":"no <b>"}' if "refused" in self.path else b"{}"
        self.send_response(403 if "refused" in self.path else 200)
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_):
        pass


def run(command, prefix, variables, arguments):
    """The exit code, the output and the messages of one program."""
    KEPT.clear()
    values = [part for name, value in variables.items() for part in (*prefix, f"{name}={value}")]
    words = [part for word in shlex.split(command) for part in (values if word == "{variables}" else [word])]
    result = subprocess.run([*words, "weekly-targets:notify", *arguments], capture_output=True, text=True)
    sent = json.dumps(KEPT, ensure_ascii=False, indent=1).replace("\\n", "\n")
    return result.returncode, NOW.sub(r"\1NOW", result.stdout.replace("\\n", "\n")).rstrip(), NOW.sub(r"\1NOW", sent)


def main():
    port = int(SERVER.rsplit(":", 1)[1])
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    language = ("DELETE FROM kimai2_user_preferences WHERE user_id = 3 AND name = 'language';"
                "INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (3, 'language', 'it');")
    change(reset + (HERE.parent / "pages.sql").read_text(encoding="utf-8") + language)
    failed = 0
    for name, variables, arguments in CASES:
        results = [run(os.environ["REFERENCE_COMMAND"], ["-e"], variables, arguments),
                   run(os.environ["PORT_COMMAND"], [], variables, arguments)]
        is_same = results[0] == results[1]
        failed += not is_same
        print("same     " if is_same else "DIFFERENT", name, f"exit {results[0][0]}", len(results[0][1]))
        if not is_same or os.environ.get("SHOW"):
            print(*(part for result in results for part in result), sep="\n")
    change(reset)
    return int(failed > 0)


if __name__ == "__main__":
    sys.exit(main())
