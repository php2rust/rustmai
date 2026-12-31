#!/usr/bin/env python3
"""Compares the assistant, with a server in place of OpenAI.

    PLUGIN_HOST=172.17.0.1 COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/ai-assistant/compare/assistant.py

The variables are those of `compare/two_factor.py`. The script is the server for
both programs, on the port 1134. Kimai needs its address in the property
`$apiUrl` of `OpenAIService.php`, and the port needs it in `AI_OPENAI_URL`.
"""

import http.client
import http.server
import json
import os
import pathlib
import re
import sys
import threading
import urllib.parse

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import restore, snapshot  # noqa: E402
from scenarios import FILES, change, sql  # noqa: E402
from sign_in import forms, new_clients  # noqa: E402

PORT = 1134
KEPT = []  # The messages of one step.
ANSWER = {}  # The status and the body for the next message.
ROWS = """
SELECT id, name, country, currency, visible, billable, timezone, number FROM kimai2_customers ORDER BY id;
SELECT id, customer_id, name, visible, billable, timezone, number FROM kimai2_projects ORDER BY id;
SELECT id, project_id, name, visible, billable, number FROM kimai2_activities ORDER BY id;
SELECT name, value FROM kimai2_configuration WHERE name LIKE 'ai%';
SELECT id, user, project_id, activity_id, start_time, end_time, duration, description, rate, internal_rate, hourly_rate,
  fixed_rate, timezone, date_tz, billable, category, exported, break FROM kimai2_timesheet ORDER BY id;
"""


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
        for message in body["messages"]:
            # The prompt has the name of the product. In PHP, `$X` is a variable without a value.
            message["content"] = message["content"].replace("Rustmai", "Kimai").replace("$X", "")
        KEPT.append((self.path, self.headers.get("Authorization"), self.headers.get("Content-Type"), body))
        answer = ANSWER["body"].encode()
        self.send_response(ANSWER["status"])
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_):
        pass


def said(content, **more):
    """What OpenAI answers."""
    return json.dumps({"choices": [{"message": {"role": "assistant", "content": content}}], **more})


def entry(**changes):
    row = {"date": "2026-03-10", "start_time": "09:00", "end_time": "10:30", "duration": 90, "description": "Foundation work",
           "project": "Shed", "client": "Wynnes", "billable": True, "rate": 90}
    return {key: value for key, value in (row | changes).items() if value != "missing"}


ENTRIES = {
    "new names": [entry()],
    "known names": [entry(project="Website", client="Ångström & Söhne")],
    "two for one new project": [entry(), entry(start_time="11:00", end_time="11:20", duration=20)],
    "only a duration": [entry(start_time=None, end_time=None, duration=45)],
    "only a begin": [entry(end_time=None)],
    "no duration": [entry(start_time=None, end_time=None, duration=None)],
    "no client": [entry(client=None)],
    "no project": [entry(project=None, client="Ångström & Söhne")],
    "project null": [entry(project="null")],
    "project before a colon": [entry(project=None, description="Website: A task: b", client="Ångström & Söhne")],
    "project before a last colon": [entry(project=None, description="Website:", client="Ångström & Söhne")],
    "unknown project before a colon": [entry(project=None, description="Web: A task", client="Ångström & Söhne")],
    "description is a project": [entry(project=None, description=" Website ", client="Ångström & Söhne")],
    "no description": [entry(description="")],
    "no project, no description": [entry(description="", project="")],
    "not billable": [entry(billable=False)],
    "no rate": [entry(rate=0)],
    "rate as a fraction": [entry(rate=33.333, duration=50)],
    "end before the begin": [entry(start_time="11:00", end_time="10:00")],
    "wrong time": [entry(start_time="nine")],
    "wrong date": [entry(date="tomorrow never")],
    "date in words": [entry(date="10 March 2026", start_time=None)],
    "long description": [entry(description="ü" * 300)],
}
KEYS = {"new": {"ai_api_key": "sk-abc"}, "none": {}, "empty": {"ai_api_key": ""}, "0": {"ai_api_key": "0"},
        "hidden": {"ai_api_key": "****-abc"}, "a list": {"ai_api_key[]": "x"}}
LOG = "9:00 - 10:30 - Shed: Foundation work <b> & ü"
# Kimai always fails here: it has a wrong default for the entries, and a new customer has no time zone.
CORRECTED = [
    ("the entries of a preview", "worker", "/ai/preview", {"entries": json.dumps([entry()])}),
    ("look: a new customer", "worker", "/ai/preview", {"entries": json.dumps([entry(client="New")])}),
    ("store: a new customer", "worker", "/ai/submit", {"entries": json.dumps([entry(client="New")])}),
]
# The name, the user, the address, the fields, and what OpenAI answers.
STEPS = [
    ("chat", "boss", "/ai/chat", {"message": "How are you? <b>"}, 200, said("Fine **ü** /", usage={"total_tokens": 7})),
    ("chat without a usage", "worker", "/ai/chat", {"message": "x"}, 200, said("Fine")),
    ("an empty answer", "worker", "/ai/chat", {"message": "x"}, 200, "{}"),
    ("no JSON", "worker", "/ai/chat", {"message": "x"}, 200, "x"),
    ("wrong key", "worker", "/ai/chat", {"message": "x"}, 401, '{"error": {"message": "Incorrect API key"}}'),
    ("error without a text", "worker", "/ai/chat", {"message": "x"}, 500, "x"),
    ("no message", "worker", "/ai/chat", {}, 200, said("Fine")),
    ("message 0", "worker", "/ai/chat", {"message": "0"}, 200, said("Fine")),
    ("a list as the message", "worker", "/ai/chat", {"message[]": "x"}, 200, said("Fine")),
    ("no user", None, "/ai/chat", {"message": "x"}, 200, said("Fine")),
    ("no log", "boss", "/ai/parse", {"timelog": ""}, 200, said("[]")),
    ("a log without entries", "boss", "/ai/parse", {"timelog": LOG}, 200, said("[]")),
    ("an answer that is no JSON", "boss", "/ai/parse", {"timelog": LOG}, 200, said("Here: []")),
    ("a log", "worker", "/ai/parse", {"timelog": LOG}, 200, said(json.dumps([entry()]))),
    ("no entries to store", "worker", "/ai/submit", {}, 200, ""),
    ("an empty list to store", "worker", "/ai/submit", {"entries": "[]"}, 200, ""),
    ("a text to store", "worker", "/ai/submit", {"entries": '"x"'}, 200, ""),
    ("no JSON to store", "worker", "/ai/submit", {"entries": "[x"}, 200, ""),
    ("no user to store", None, "/ai/submit", {"entries": json.dumps([entry()])}, 200, ""),
    *((f"look: {name}", "worker", "/ai/parse", {"timelog": LOG}, 200, said(json.dumps(entries))) for name, entries in ENTRIES.items()),
    *((f"store: {name}", "worker", "/ai/submit", {"entries": json.dumps(entries)}, 200, "") for name, entries in ENTRIES.items()),
    *((f"the key: {name}", "boss", "/admin/ai_settings", fields, 200, "") for name, fields in KEYS.items()),
    ("the key of a worker", "worker", "/admin/ai_settings", {"ai_api_key": "sk-x"}, 200, ""),
    ("the script", None, "/bundles/ai/js/ai-chat.js", None, 200, ""),
    ("the style", None, "/bundles/ai/css/ai-chat.css", None, 200, ""),
]


def send(client, path, fields, signed_in):
    connection = http.client.HTTPConnection(client.address, timeout=30)
    headers = {"Content-Type": "application/x-www-form-urlencoded"}
    if signed_in:
        headers["Cookie"] = "; ".join(f"{name}={value}" for name, value in client.cookies.items())
    method = "GET" if fields is None else "POST"
    connection.request(method, path, urllib.parse.urlencode(fields or {}), headers)
    response = connection.getresponse()
    body = response.read().decode()
    kind = (response.getheader("Content-Type") or "").split(";")[0].replace("application/javascript", "text/javascript")
    # The pages for errors and the script are not the same, but their status is.
    return response.status, (response.getheader("Location") or kind).removeprefix(f"http://{client.address}"), body if kind == "application/json" else ""


def main():
    server = http.server.ThreadingHTTPServer(("0.0.0.0", PORT), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    key = "DELETE FROM kimai2_configuration WHERE name = 'ai.openai_api_key';"
    change(f"""{reset}{key} INSERT INTO kimai2_configuration (name, value) VALUES ('ai.openai_api_key', 'a key');
        INSERT INTO kimai2_customers (name, country, currency, visible, billable, timezone)
          VALUES ('Wynnes', 'US', 'USD', 1, 1, 'UTC'), ('Unknown Client', 'US', 'USD', 1, 1, 'UTC');""")
    snapshot()
    sessions = {None: new_clients()}
    for user in ("boss", "worker"):
        clients = sessions[user] = new_clients()
        pages = [client.request("GET", "/en/login") for client in clients]
        for client, form in zip(clients, forms(clients, pages, user, accounts[user])):
            client.request("POST", "/en/login_check", form)
    names = sys.argv[1:]
    same = total = 0
    for name, user, path, fields, status, body in STEPS:
        if names and not any(part in name for part in names):
            continue
        results = []
        for client in sessions[user]:
            restore()
            KEPT.clear()
            ANSWER.update(status=status, body=body)
            answer = send(client, path, fields, user is not None)
            results.append((answer, list(KEPT), sql(ROWS).splitlines()))
        is_same = results[0] == results[1]
        same += is_same
        total += 1
        print("same     " if is_same else "DIFFERENT", name, *results[0][0][:2], re.sub(r"\s+", " ", results[0][0][2])[:80])
        if not is_same:
            for index, part in enumerate(("answer", "messages", "rows")):
                if results[0][index] != results[1][index]:
                    old, new = (result[index] for result in results)
                    if part == "rows":
                        old, new = [row for row in old if row not in new], [row for row in new if row not in old]
                    print(f"  {part}\n    Kimai: {old}\n    port:  {new}")
    for name, user, path, fields in CORRECTED:
        restore()
        kimai, port = (send(client, path, fields, True) for client in sessions[user])
        is_correct = kimai[0] == 500 and port[0] == 200
        same += is_correct
        total += 1
        print("corrected" if is_correct else "DIFFERENT", name, kimai, port)
    restore()
    change(reset + key)
    print(f"{same} of {total} answers are the same")
    return 0 if total and same == total else 1


if __name__ == "__main__":
    sys.exit(main())
