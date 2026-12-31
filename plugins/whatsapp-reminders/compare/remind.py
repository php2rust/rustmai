#!/usr/bin/env python3
"""Compares the console command and its messages.

    REFERENCE_COMMAND='docker exec {variables} kimai bin/console' PORT_COMMAND='env {variables} target/debug/...' \\
        KIMAI_SHELL='docker exec -i kimai sh' DATA_DIR=... \\
        WHATSAPP_REMINDERS_API=http://172.18.0.1:1138 DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/whatsapp-reminders/compare/remind.py

The script is the server of Meta and of ArabyBot at `WHATSAPP_REMINDERS_API`.
`{variables}` stands for more variables of one command, each as `-e NAME=value`
for `docker` or `NAME=value`. `KIMAI_SHELL` and `DATA_DIR` are for the file
with the messages that are already sent.
"""

import datetime
import http.server
import json
import os
import pathlib
import shlex
import subprocess
import sys
import threading

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402

SERVER = os.environ["WHATSAPP_REMINDERS_API"]
STATE = "whatsapp-reminders.json"
KEPT = []  # The messages of one run.
ANSWER = [200]  # The status of each answer, or 0 for none.
UTC = datetime.timezone.utc
SETTINGS = {"token": " tok-1 ", "phone_number_id": "+10 98", "weekdays": "monday,tuesday,wednesday,thursday,friday,saturday,sunday"}
NUMBER, TIMER, DAY = "whatsapp_number", "whatsapp_timer", "whatsapp_day"
WORKER = {NUMBER: "+٢٠ ١٠٠ ١٢٣ ٤٥٦٧", TIMER: "1", DAY: "0"}
ON_DAYS = {NUMBER: "0049 151 23456789", TIMER: "0", DAY: "1"}
DAYS = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
WEEK = {f"work_{day}": "28800" for day in DAYS}
TEST = ["--test", "worker"]
ARABYBOT = {"provider": "arabybot", "phone_number_id": ""}


def day(back):
    """The name of a day before today."""
    return DAYS[(datetime.datetime.now(UTC) - datetime.timedelta(days=back)).weekday()]


# A case: its name, the settings, the preferences, the hour of the user, the records (the hours since the begin and the
# length), the status of the answers, and the arguments of each run.
CASES = [
    ("no token", {"token": ""}, WORKER, 12, [], 200, [[]]),
    ("no template", {"template": " "}, WORKER, 12, [], 200, [[]]),
    ("no phone number", {"phone_number_id": ""}, WORKER, 12, [], 200, [[]]),
    ("no preferences", {}, {}, 12, [(20, None)], 200, [[]]),
    ("a long timer", {}, WORKER, 12, [(11, None), (2, None), (300, 4)], 200, [[], []]),
    ("three timers", {}, {**WORKER, NUMBER: "+4915112345678"}, 12, [(11, None), (99, None), (10, None)], 200, [[], []]),
    ("other hours", {"timer_hours": "1"}, WORKER, 12, [(2, None)], 200, [[]]),
    ("no hours", {"timer_hours": ""}, WORKER, 12, [(2, None), (0.5, None)], 200, [[]]),
    ("a wrong number", {}, {**WORKER, NUMBER: "0100 123 4567"}, 12, [(11, None)], 200, [[]]),
    ("at night", {}, WORKER, 23, [(11, None)], 200, [[]]),
    ("early", {}, WORKER, 6, [(11, None)], 200, [[]]),
    ("in the morning", {}, WORKER, 7, [(11, None)], 200, [[]]),
    ("in the evening", {}, WORKER, 21, [(11, None)], 200, [[]]),
    ("in German", {"template_language": "de_AT"}, WORKER, 12, [(11, None)], 200, [[], TEST]),
    ("in Arabic", {"template_language": "ar"}, WORKER, 12, [(11, None)], 200, [[], TEST]),
    ("in a language without texts", {"template_language": "nl"}, WORKER, 12, [(11, None)], 200, [[]]),
    ("no language", {"template_language": ""}, WORKER, 12, [(11, None)], 200, [[]]),
    ("ArabyBot", ARABYBOT, WORKER, 12, [(11, None)], 200, [[], TEST]),
    ("refused", {}, WORKER, 12, [(11, None)], 401, [[], [], [], []]),
    ("refused by ArabyBot", ARABYBOT, WORKER, 12, [(11, None)], 422, [[], TEST]),
    ("perhaps", {}, WORKER, 12, [(11, None)], 202, [[], []]),
    ("no answer", {}, WORKER, 12, [(11, None)], 0, [[], []]),
    ("a redirect", {}, WORKER, 12, [(11, None)], 302, [[], TEST]),
    ("a day without time", {}, ON_DAYS, 12, [], 200, [[], []]),
    ("a day with time", {}, ON_DAYS, 12, [(26, 2)], 200, [[], []]),
    ("a day with a timer", {}, ON_DAYS, 12, [(26, None)], 200, [[]]),
    ("both kinds", {}, {**ON_DAYS, TIMER: "1"}, 12, [(60, None)], 200, [[], []]),
    ("too early for a day", {"day_hour": "13"}, ON_DAYS, 12, [], 200, [[]]),
    ("after a free day", {"weekdays": f"{day(0)},{day(3)}"}, ON_DAYS, 12, [], 200, [[]]),
    ("on a free day", {"weekdays": day(1)}, ON_DAYS, 12, [], 200, [[]]),
    ("one working day", {"weekdays": day(0)}, ON_DAYS, 12, [], 200, [[]]),
    ("no working days", {"weekdays": ""}, ON_DAYS, 12, [], 200, [[]]),
    ("a contract", {}, {**ON_DAYS, **WEEK, "work_contract_type": "day"}, 12, [], 200, [[]]),
    ("a contract without a day", {}, {**ON_DAYS, **WEEK, "work_contract_type": "day", f"work_{day(1)}": "0"}, 12, [], 200, [[]]),
    ("a contract that ended", {}, {**ON_DAYS, **WEEK, "work_contract_type": "day", "work_last_day": "2020-01-01"}, 12, [], 200, [[]]),
    ("a test", {}, WORKER, 23, [], 200, [TEST, ["--test", "nobody"], ["--test", "WORKER"], ["--test", "worker@example.com"]]),
    ("a test without a number", {}, {}, 12, [], 200, [TEST]),
    ("a test with an error", {}, WORKER, 12, [], 500, [TEST]),
    ("a test without an answer", {}, WORKER, 12, [], 0, [TEST]),
    ("a test without a decision", {}, WORKER, 12, [], 202, [TEST]),
]


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        key = self.headers["Authorization"]
        KEPT.append((self.path, key, self.headers["Content-Type"], body))
        if not ANSWER[0]:
            self.close_connection = True
            return
        said = {"messages": [{"id": "1"}]}
        if ANSWER[0] >= 300 and self.path == "/messages/template":
            said = {"success": False, "error_code": "X", "message": "القالب", "message_en": f"No\n such  template for {key}"}
        elif ANSWER[0] >= 300:
            said = {"error": {"message": f"Refused for {key} " + "long " * 80, "code": 132001}}
        data = json.dumps(said).encode()
        self.send_response(ANSWER[0])
        if ANSWER[0] == 302:
            self.send_header("Location", SERVER + "/other")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def text(value):
    return "'" + str(value).replace("'", "''") + "'"


def prepare(settings, preferences, hour, records):
    """The rows of one case for the user `worker` (2)."""
    now = datetime.datetime.now(UTC)
    shift = (hour - now.hour + 11) % 24 - 11
    preferences = {**preferences, "timezone": f"Etc/GMT{-shift:+d}" if shift else "UTC"}
    rows = [f"('whatsapp_reminders.{name}', {text(value)})" for name, value in {**SETTINGS, **settings}.items()]
    own = [f"(2, {text(name)}, {text(value)})" for name, value in preferences.items()]
    statements = [
        "DELETE FROM kimai2_configuration WHERE name LIKE 'whatsapp_reminders.%';",
        f"INSERT INTO kimai2_configuration (name, value) VALUES {', '.join(rows)};",
        "DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND (name LIKE 'whatsapp%' OR name LIKE 'work_%' OR name = 'timezone');",
        f"INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES {', '.join(own)};",
        "DELETE FROM kimai2_timesheet WHERE id >= 5000;",
        "UPDATE kimai2_timesheet SET end_time = start_time, duration = 0 WHERE end_time IS NULL;",
    ]
    for number, (ago, length) in enumerate(records):
        begin = now - datetime.timedelta(hours=ago, seconds=20)
        end = "NULL" if length is None else f"'{begin + datetime.timedelta(hours=length):%F %T}'"
        statements.append(
            "INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, timezone, date_tz, rate,"
            f" exported, billable, category) VALUES ({5000 + number}, 2, 1, 1, '{begin:%F %T}', {end},"
            f" {'NULL' if length is None else int(length * 3600)}, 'UTC', '{begin:%F}', 0, 0, 1, 'work');")
    change("".join(statements))


def forget():
    """No message is sent yet."""
    (pathlib.Path(os.environ["DATA_DIR"]) / STATE).unlink(missing_ok=True)
    command = f"rm -f /opt/kimai/var/data/{STATE}"
    subprocess.run(shlex.split(os.environ["KIMAI_SHELL"]), input=command, text=True, check=True)


def run(command, prefix, arguments):
    """The exit code, the output and the messages of one run."""
    KEPT.clear()
    values = [*prefix, f"WHATSAPP_REMINDERS_API={SERVER}/"]
    words = [part for word in shlex.split(command) for part in (values if word == "{variables}" else [word])]
    result = subprocess.run([*words, "kimai:whatsapp:remind", *arguments], capture_output=True, text=True)
    return result.returncode, result.stdout.rstrip(), list(KEPT)


def main():
    port = int(SERVER.rsplit(":", 1)[1])
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset)
    commands = [(os.environ["REFERENCE_COMMAND"], ["-e"]), (os.environ["PORT_COMMAND"], [])]
    same = []
    for name, settings, preferences, hour, records, status, runs in CASES:
        ANSWER[0] = status
        prepare(settings, preferences, hour, records)
        forget()
        results = [[run(*command, arguments) for arguments in runs] for command in commands]
        same.append(results[0] == results[1])
        print("same     " if same[-1] else "DIFFERENT", name, [(code, len(sent)) for code, _, sent in results[0]])
        if not same[-1] or os.environ.get("SHOW"):
            print(*(json.dumps(result, ensure_ascii=False, indent=1) for result in results), sep="\n")
    forget()
    change("DELETE FROM kimai2_timesheet WHERE id >= 5000; DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND "
           "(name LIKE 'whatsapp%' OR name LIKE 'work_%' OR name = 'timezone');" + reset)
    print(f"{sum(same)} of {len(same)} the same")
    return int(not all(same))


if __name__ == "__main__":
    sys.exit(main())
