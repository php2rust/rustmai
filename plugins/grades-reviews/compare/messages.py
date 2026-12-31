#!/usr/bin/env python3
"""Compares the messages after an invoice, and the console command.

    REFERENCE_COMMAND='docker exec kimai bin/console' PORT_COMMAND='env GRADES_REVIEWS_URL=... target/debug/...' \\
        GRADES_REVIEWS_URL=http://172.18.0.1:1135 DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/grades-reviews/compare/messages.py

The script is the server at `GRADES_REVIEWS_URL`. The port reads this address.
For Kimai, change the constant `BASE_URL` in a copy of the plugin. The other
variables are those of `compare/scenarios.py`.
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

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, SERVERS, change, sign_in  # noqa: E402

SERVER = os.environ["GRADES_REVIEWS_URL"]
BUSINESS = "0a1b2c3d-4e5f-6789-abcd-ef0123456789"
KEPT = []  # The messages of one case.
ANSWER = [200, "{}"]  # The answer of the server to each request, or the texts for more than one page.
SETTINGS = {"enabled": "1", "api_key": " secret ", "business": BUSINESS.upper(), "trigger": "paid"}
OTHER = "11111111-2222-3333-4444-555555555555"
# The name of a case, its settings, its customer, and the steps of its invoice.
INVOICES = [
    ("paid", {}, {}, ["paid"]),
    ("paid two times", {}, {}, ["paid", "paid"]),
    ("paid again after another status", {}, {}, ["paid", "pending", "paid"]),
    ("canceled", {}, {}, ["canceled"]),
    ("not enabled", {"enabled": "0"}, {}, ["paid"]),
    ("no key", {"api_key": ""}, {}, ["paid"]),
    ("a wrong business", {"business": "x"}, {}, ["paid"]),
    ("only for new invoices", {"trigger": "created"}, {}, ["paid"]),
    ("an unknown moment", {"trigger": "x"}, {}, ["paid"]),
    ("no address", {}, {"email": None, "invoice_email": None}, ["paid"]),
    ("a wrong address", {}, {"email": "x", "invoice_email": "a@example.com"}, ["paid"]),
    ("the address for invoices", {}, {"email": "", "invoice_email": " a@example.com "}, ["paid"]),
    ("no contact", {}, {"contact": ""}, ["paid"]),
    ("a long name with signs", {}, {"contact": None, "name": "Ä/<b>\"" + "ü" * 140}, ["paid"]),
]
PAGE = {"data": [{"uuid": BUSINESS, "name": "One <b>", "location_nickname": "Ü"}, {"uuid": "x"}, "x", {"uuid": OTHER}]}
COMMANDS = [
    ("no key", {"api_key": " "}, 200, ["{}"]),
    ("no business", {}, 200, ["{}"]),
    ("a wrong answer", {}, 200, ["x"]),
    ("the businesses", {}, 200, [json.dumps(PAGE)]),
    ("two pages", {}, 200, [json.dumps({**PAGE, "meta": {"has_more": True, "next_cursor": "a b&c"}}), json.dumps(PAGE)]),
    ("too many pages", {}, 200, [json.dumps({**PAGE, "meta": {"has_more": 1, "next_cursor": "a"}})] * 9),
    ("a wrong key", {}, 401, ["{}"]),
    ("a closed key", {}, 403, ["{}"]),
    ("an error", {}, 500, ["{}"]),
    ("a redirect", {}, 302, ["{}"]),
]


class Handler(http.server.BaseHTTPRequestHandler):
    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        names = ("Authorization", "Accept", "Content-Type")
        # The two programs can write the same JSON with other escapes.
        KEPT.append((self.command, self.path, json.loads(body) if body else "", *(self.headers.get(name) for name in names)))
        status, texts = ANSWER
        text = (texts[min(len(KEPT), len(texts)) - 1] if isinstance(texts, list) else texts).encode()
        self.send_response(status)
        if status == 302:
            self.send_header("Location", SERVER + "/other")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)

    do_GET = do_POST = answer

    def log_message(self, *_):
        pass


def text_of(value):
    return "NULL" if value is None else "'" + value.replace("'", "''") + "'"


def prepare(settings, customer):
    """The settings and an invoice of one case."""
    rows = ", ".join(f"('grades_reviews.{name}', {text_of(value)})" for name, value in {**SETTINGS, **settings}.items())
    fields = {"email": "customer@example.com", "invoice_email": None, "contact": "A Person", "name": "Customer", **customer}
    changes = ", ".join(f"{name} = {text_of(value)}" for name, value in fields.items())
    change(f"""DELETE FROM kimai2_configuration WHERE name LIKE 'grades_reviews.%';
        INSERT INTO kimai2_configuration (name, value) VALUES {rows};
        UPDATE kimai2_customers SET {changes} WHERE id = 1;
        DELETE FROM kimai2_invoices WHERE id = 941;
        INSERT INTO kimai2_invoices (id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency,
            status, due_days, vat, invoice_filename) VALUES
            (941, 1, 1, '2026/001', '2026-03-02 22:30:00', 'UTC', 119, 19, 'EUR', 'new', 14, 19, 'a.pdf');""")


def send_steps(address, opener, steps):
    """Gives the invoice each status."""
    results = []
    for status in steps:
        page = opener.open(f"{address}/en/invoice/show").read().decode()
        found = re.search(r'id="status-token" data-value="([^"]+)"', page)
        if found is None:
            sys.exit("the list of the invoices has no token")
        body = urllib.parse.urlencode({"_token": found[1]}).encode()
        try:
            answer = opener.open(f"{address}/en/invoice/change-status/941/{status}", body)
        except urllib.error.HTTPError as error:
            answer = error
        results.append((answer.status, (answer.headers.get("Location") or "").replace(address, "")))
    time.sleep(0.2)
    return results


def run(command, arguments):
    result = subprocess.run([*shlex.split(command), *arguments], capture_output=True, text=True)
    return result.returncode, result.stdout.rstrip()


def report(name, results):
    is_same = results[0] == results[1]
    print("same     " if is_same else "DIFFERENT", name, *(results[:1] if is_same else results))
    return is_same


def main():
    port = int(SERVER.rsplit(":", 1)[1])
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    password = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))["boss"]
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset)
    openers = [(address, sign_in(address, "boss", password)) for address in SERVERS.values()]
    same = []
    for name, settings, customer, steps in INVOICES:
        results = []
        for address, opener in openers:
            prepare(settings, customer)
            KEPT.clear()
            results.append((send_steps(address, opener, steps), list(KEPT)))
        same.append(report(f"invoice: {name}", results))
    prepare({}, {})
    commands = [os.environ["REFERENCE_COMMAND"], os.environ["PORT_COMMAND"]]
    for name, settings, status, texts in COMMANDS:
        prepare(settings, {})
        ANSWER[:] = [status, texts]
        results = []
        for command in commands:
            KEPT.clear()
            results.append((run(command, ["grades-reviews:businesses"]), list(KEPT)))
        same.append(report(f"command: {name}", results))
    change("DELETE FROM kimai2_configuration WHERE name LIKE 'grades_reviews.%'; DELETE FROM kimai2_invoices WHERE id = 941;"
           + reset)
    print(sum(same), "of", len(same), "are the same")
    return int(not all(same))


if __name__ == "__main__":
    sys.exit(main())
