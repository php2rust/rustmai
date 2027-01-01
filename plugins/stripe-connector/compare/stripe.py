#!/usr/bin/env python3
"""Compares the payment links of new invoices and the two commands.

    COMPARE_USERS=boss:password STRIPE_FILES=/tmp/stripe STRIPE_ADDRESS=172.18.0.1 \\
        REFERENCE_CONSOLE='docker exec -i ... php /opt/kimai/bin/console' PORT_CONSOLE='rustmai-with-plugins' \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/stripe-connector/compare/stripe.py [STEP ...]

The script is the server of Stripe at port 443 of `STRIPE_ADDRESS`. Put the name
`api.stripe.com` with this address in the file `/etc/hosts` of both computers.
`python3 plugins/stripe-connector/compare/stripe.py files` makes the
certificates in the new directory `STRIPE_FILES`. Both programs must trust
`ca.crt` there: add it to `data/ca-certificates.crt` of the PHP package
`stripe/stripe-php`, and give the port `SSL_CERT_FILE`. Both servers need the
variables of `SETTINGS`; `getenv()` of Apache reads them from `SetEnv`. The
script adds them to the consoles itself: the words `{variables}` in
`REFERENCE_CONSOLE` become `-e NAME=VALUE`, and in `PORT_CONSOLE` only
`NAME=VALUE`. Each step begins with the same database, and the script compares
the output, the requests to Stripe and the rows. See `compare/forms.py` for the
other variables. Use only a test database.
"""

import copy
import http.server
import io
import json
import os
import pathlib
import re
import shlex
import ssl
import subprocess
import sys
import threading
import time
import urllib.parse
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

import invoices  # noqa: E402
from forms import ROWS, forget, restore, snapshot  # noqa: E402
from scenarios import FILES, SERVERS, change, differences, sql  # noqa: E402

DIRECTORY = pathlib.Path(os.environ["STRIPE_FILES"])
HOST = "api.stripe.com"
INSTANCE = "0a1b2c3d-4e5f-4a6b-8c7d-0123456789ab"
PREFIX = "KIMAI_STRIPE_CONNECTOR_"
SETTINGS = {
    "ENABLED": "true", "PAYMENT_LINKS_ENABLED": "1", "RECONCILIATION_ENABLED": "TRUE", "INSTANCE_ID": INSTANCE.upper(),
    "STRIPE_API_KEY": "rk_test_compare",
}
NOW = int(time.time())
DAY = 86_400
OLD = NOW - 30 * DAY
LINKS, SESSIONS, INTENTS, CHARGES = "/v1/payment_links", "/v1/checkout/sessions", "/v1/payment_intents", "/v1/charges"
NAME = "${invoice.stripe.payment_url}"
NO_JSON = (200, "<p>no</p>")


def error(status: int) -> tuple:
    return status, {"error": {"type": "invalid_request_error", "message": f"No <{status}>"}}


def metadata(number: str = "R-1", amount: int = 11900, currency: str = "eur", **more) -> dict:
    values = {
        "integration": "kimai-stripe-connector", "integration_version": "1", "kimai_instance": INSTANCE, "invoice_number": number,
        "invoice_amount": str(amount), "invoice_currency": currency, **more,
    }
    return {name: value for name, value in values.items() if value is not None}


def link(name: str, values, **more) -> dict:
    data = {"id": name, "object": "payment_link", "active": True, "created": OLD, "metadata": values, "url": f"https://buy.stripe.com/{name}", **more}
    return {key: value for key, value in data.items() if value != "missing"}


def payment(name: str, values: dict, session=None, intent=None, charge=None) -> dict:
    """The objects of a payment that is complete, with changes."""
    amount, currency = int(values["invoice_amount"]), values["invoice_currency"]
    objects = {
        f"{SESSIONS}/{name}": {
            "id": f"cs_{name}", "object": "checkout.session", "status": "complete", "payment_status": "paid", "amount_total": amount,
            "currency": currency, "payment_link": name.split(".")[0], "payment_intent": f"pi_{name}", "metadata": values, **(session or {}),
        },
        f"{INTENTS}/pi_{name}": {
            "id": f"pi_{name}", "object": "payment_intent", "status": "succeeded", "amount": amount, "amount_received": amount,
            "currency": currency, "latest_charge": f"ch_{name}", "metadata": values, **(intent or {}),
        },
        f"{CHARGES}/ch_{name}": {
            "id": f"ch_{name}", "object": "charge", "paid": True, "captured": True, "refunded": False, "disputed": False, "amount": amount,
            "amount_captured": amount, "amount_refunded": 0, "currency": currency, "payment_intent": f"pi_{name}", "created": 1774998000,
            **(charge or {}),
        },
    }
    return {path: {key: value for key, value in data.items() if value != "missing"} for path, data in objects.items()}


class Stripe(http.server.BaseHTTPRequestHandler):
    """Answers as the server of Stripe, and keeps the requests."""

    links: list = []
    objects: dict = {}
    # Answers in place of those for a method and a path, one for each request; `None` is the usual one.
    other: dict = {}
    page = 100
    requests: list = []

    def listed(self, path: str, query: dict) -> dict:
        if path == LINKS:
            found = self.links
        else:
            name = query["payment_link"][0]
            found = [data for key, data in self.objects.items() if key.startswith(f"{SESSIONS}/") and key.split("/")[-1].split(".")[0] == name]
        start = query.get("starting_after", [None])[0]
        first = next((place + 1 for place, data in enumerate(found) if data["id"] == start), 0)
        last = first + self.page
        return {"object": "list", "url": path, "has_more": last < len(found), "data": found[first:last]}

    def content(self, path: str, query: dict, body: dict):
        waiting = self.other.get(f"{self.command} {path}", [])
        answer = waiting.pop(0) if waiting else None
        if answer is not None and answer != "done":
            return answer
        if self.command == "GET" and path in (LINKS, SESSIONS):
            return self.listed(path, query)
        if self.command == "GET" and path.startswith(f"{LINKS}/"):
            return next(data for data in self.links if data["id"] == path.rpartition("/")[2])
        if self.command == "GET":
            return self.objects.get(path, error(404))
        if path == LINKS:
            values = {name: body[f"metadata[{name}]"][0] for name in metadata()}
            self.links.append(link("plink_new", values))
            return error(500) if answer == "done" else self.links[-1]
        found = next(data for data in self.links if data["id"] == path.rpartition("/")[2])
        found["active"] = body["active"][0] == "true"
        return found

    def answer(self) -> None:
        path, _, query = self.path.partition("?")
        content = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        query, body = (urllib.parse.parse_qs(text, keep_blank_values=True) for text in (query, content))
        names = ("Authorization", "Stripe-Version", "Idempotency-Key", "Content-Type")
        headers = [f"{name}: {self.headers[name]}" for name in names if self.headers[name] and (name != "Content-Type" or body)]
        self.requests.append(" ".join([self.command, path, json.dumps(query, sort_keys=True), *headers, *(f"{key}={value}" for key, value in body.items())]))
        answer = self.content(path, query, body)
        if answer == "closed":
            self.close_connection = True
            return
        status, data = answer if isinstance(answer, tuple) else (200, answer)
        content = (data if isinstance(data, str) else json.dumps(data)).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    do_GET = do_POST = answer

    def log_message(self, *_) -> None:
        pass


def make_files() -> None:
    """The certificates of an authority and of the server."""
    def openssl(*arguments, content=None):
        return subprocess.run(["openssl", *map(str, arguments)], input=content, check=True, capture_output=True).stdout

    DIRECTORY.mkdir()
    ca, key = DIRECTORY / "ca.crt", DIRECTORY / "ca.key"
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", ca, "-days", 30, "-subj", "/CN=Compare Stripe CA")
    question = openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", DIRECTORY / "server.key", "-subj", "/CN=stripe")
    (DIRECTORY / "names").write_text(f"subjectAltName=DNS:{HOST}\nbasicConstraints=CA:FALSE\n", encoding="utf-8")
    openssl("x509", "-req", "-CA", ca, "-CAkey", key, "-out", DIRECTORY / "server.crt", "-days", 30, "-extfile", DIRECTORY / "names", content=question)


def serve() -> None:
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(DIRECTORY / "server.crt", DIRECTORY / "server.key")
    server = http.server.ThreadingHTTPServer((os.environ["STRIPE_ADDRESS"], 443), Stripe)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def word_file() -> bytes:
    """A document with all values of an invoice and the address."""
    target = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(invoices.word_file(True))) as source, zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as file:
        for entry in source.namelist():
            content = source.read(entry).decode()
            if entry == "word/document.xml":
                content = content.replace("<w:body>", f"<w:body><w:p><w:r><w:t>Pay at {NAME}!</w:t></w:r></w:p>")
            file.writestr(entry, content)
    return target.getvalue()


class Consoles:
    """The commands of both servers."""

    def __init__(self):
        self.programs = [(os.environ["REFERENCE_CONSOLE"], "-e "), (os.environ["PORT_CONSOLE"], "")]

    def run(self, place: int, command: list[str], settings: dict) -> list[str]:
        settings = {name: value for name, value in {**SETTINGS, **settings}.items() if value is not None}
        program, option = self.programs[place]
        words = " ".join(f"{option}{shlex.quote(f'{PREFIX}{name}={value}')}" for name, value in settings.items())
        command = [*shlex.split(program.replace("{variables}", words)), *command, "--no-ansi"]
        result = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=False)
        # Both write a log, each in its own form.
        lines = [line.rstrip() for line in result.stdout.splitlines() if not re.match(r"^(\d{4}-\d\d-\d\dT|\d\d:\d\d:\d\d )", line)]
        return [f"exit code {result.returncode}", *lines]


def bills() -> list[tuple]:
    """The name, the change of the database, the links, the other answers and the customer of each step in the browser."""
    number, amount = "P-00009", 125813
    same = metadata(number, amount)
    other = {"GET /v1/payment_links": [error(500)]}
    create = "POST /v1/payment_links"
    free = "UPDATE kimai2_kimai_expenses_community SET cost = 0;" if "MORE_SETTINGS" in os.environ else ""
    steps = [
        ("new link", "", [], {}), ("known link", "", [link("plink_1", same)], {}),
        ("links of others", "", [link("plink_1", {}), link("plink_2", metadata(number, amount, kimai_instance="x")), link("plink_3", metadata("other", amount)),
                                 link("plink_4", metadata(number, amount, integration="x")), link("plink_5", [])], {}),
        ("other amount", "", [link("plink_1", metadata(number, 1))], {}), ("other currency", "", [link("plink_1", metadata(number, amount, "usd"))], {}),
        ("inactive link", "", [link("plink_1", same, active=False)], {}), ("two links", "", [link("plink_1", same), link("plink_2", same)], {}),
        ("two amounts", "", [link("plink_1", same), link("plink_2", metadata(number, 1))], {}),
        ("other version", "", [link("plink_1", metadata(number, amount, integration_version="2"))], {}),
        ("capital currency", "", [link("plink_1", metadata(number, amount, "EUR"))], {}), ("no amount", "", [link("plink_1", metadata(number, None))], {}),
        ("numbers as names", "", [link("plink_1", {"1": "x"})], {}), ("list as metadata", "", [link("plink_1", ["x"])], {}),
        ("plain address", "", [link("plink_1", {}, url="http://buy.stripe.com/1")], {}), ("wrong address", "", [link("plink_1", {}, url="https://")], {}),
        ("no state", "", [link("plink_1", {}, active="missing")], {}), ("no metadata", "", [link("plink_1", None)], {}), ("blank id", "", [link(" ", {})], {}),
        ("server error", "", [], other), ("no connection", "", [], {"GET /v1/payment_links": ["closed"]}), ("no JSON", "", [], {"GET /v1/payment_links": [NO_JSON]}),
        ("no list", "", [], {"GET /v1/payment_links": [{"data": []}]}), ("wrong key", "", [], {"GET /v1/payment_links": [error(401)]}),
        ("error without JSON", "", [], {create: [(400, "no")]}), ("error without a reason", "", [], {create: [(400, {"a": 1})]}),
        ("refused", "", [], {create: [error(400)]}), ("card error", "", [], {create: [error(402)]}), ("created with an error", "", [], {create: ["done"]}),
        ("not created", "", [], {create: [error(503)]}), ("not created, no connection", "", [], {create: ["closed"]}),
        ("not created, then an error", "", [], {create: [error(500)], "GET /v1/payment_links": [None, error(500)]}),
        ("created without an address", "", [], {create: [{"id": "plink_x"}]}), ("created for another amount", "", [], {create: [link("plink_x", metadata(number, 5))]}),
        ("created, inactive", "", [], {create: [link("plink_x", same, active=False)]}), ("redirect", "", [], {"GET /v1/payment_links": [(302, {})]}),
        ("currency without cents", "UPDATE kimai2_customers SET currency = 'JPY';", [], {}), ("unknown currency", "UPDATE kimai2_customers SET currency = 'XXX';", [], {}),
        ("small currency letters", "UPDATE kimai2_customers SET currency = 'USD';", [], {}),
        ("nothing to pay", f"UPDATE kimai2_timesheet SET rate = 0; {free}", [], {}), ("too much to pay", "UPDATE kimai2_timesheet SET rate = 2000000;", [], {}),
    ]
    return steps


def commands() -> list[tuple]:
    """The name, the links, the objects, the other answers, the settings and the arguments of each step in the console."""
    values, old = metadata(), metadata("GONE")
    one, gone = [link("plink_1", values)], [link("plink_9", old)]
    unpaid = {"status": "expired", "payment_status": "unpaid", "payment_intent": None}
    steps: list[tuple] = []

    def reconcile(name, links=None, objects=None, other=None, settings=None, *arguments):
        steps.append((f"reconcile {name}", one if links is None else links, objects or {}, other or {}, settings or {}, ["kimai:stripe:reconcile", *arguments]))

    def clean(name, links=None, objects=None, other=None, settings=None, *arguments):
        steps.append((f"clean {name}", gone if links is None else links, objects or {}, other or {}, settings or {}, ["kimai:stripe:cleanup", *arguments]))

    for command in (reconcile, clean):
        command("unknown option", None, None, None, None, "--x")
        command("without links", [])
        for name, settings in {
            "off": {"ENABLED": "0"}, "not set": dict.fromkeys(SETTINGS), "no reconciliation": {"RECONCILIATION_ENABLED": "false"}, "empty switch": {"ENABLED": ""},
            "wrong switch": {"PAYMENT_LINKS_ENABLED": "yes"}, "no instance": {"INSTANCE_ID": None}, "wrong instance": {"INSTANCE_ID": "x"},
            "zero instance": {"INSTANCE_ID": "00000000-0000-0000-0000-000000000000"}, "instance of version 9": {"INSTANCE_ID": INSTANCE.replace("-4a", "-9a")},
            "instance of another kind": {"INSTANCE_ID": INSTANCE.replace("-8c", "-7c")}, "no key": {"STRIPE_API_KEY": None}, "secret key": {"STRIPE_API_KEY": "sk_test_x"},
            "short key": {"STRIPE_API_KEY": "rk_live_"}, "key with a space": {"STRIPE_API_KEY": "rk_live_a b"}, "live key": {"STRIPE_API_KEY": "rk_live_x"},
            "two keys": {"STRIPE_API_KEY_FILE": "/tmp/key"}, "no key file": {"STRIPE_API_KEY": None, "STRIPE_API_KEY_FILE": "/tmp/no-key"},
            "blank key file": {"STRIPE_API_KEY": None, "STRIPE_API_KEY_FILE": ""}, "empty key file": {"STRIPE_API_KEY": None, "STRIPE_API_KEY_FILE": "/dev/null"},
            "wrong settings, but off": {"ENABLED": "0", "INSTANCE_ID": "x"}, "no days": {"CLEANUP_GRACE_DAYS": "0"}, "many days": {"CLEANUP_GRACE_DAYS": "3651"},
            "too many days": {"CLEANUP_GRACE_DAYS": "99999999999999999999"}, "days as a word": {"CLEANUP_GRACE_DAYS": "1d"}, "empty days": {"CLEANUP_GRACE_DAYS": ""},
        }.items():
            command(name, None, None, None, settings)
        for status in (400, 401, 403, 404, 408, 409, 429, 500):
            command(f"error {status}", None, None, {f"GET {LINKS}": [error(status)]})
            command(f"error {status} of the sessions", None, None, {f"GET {SESSIONS}": [error(status)]})
        command("no JSON", None, None, {f"GET {LINKS}": [NO_JSON]})
        command("no JSON in the sessions", None, None, {f"GET {SESSIONS}": [NO_JSON]})
        command("no connection", None, None, {f"GET {LINKS}": ["closed"]})
        for name, more in {
            "no instance": {"kimai_instance": None}, "blank instance": {"kimai_instance": " "}, "another instance": {"kimai_instance": "x"},
            "another program": {"integration": "x"}, "another version": {"integration_version": "2"}, "no number": {"invoice_number": None},
            "no money": {"invoice_amount": "0"}, "big money": {"invoice_amount": "100000000"}, "long money": {"invoice_amount": "9" * 30},
            "money of Japan": {"invoice_currency": "jpy"}, "capitals": {"invoice_currency": "EUR"}, "long number": {"invoice_number": "é" * 501},
        }.items():
            command(f"link with {name}", [link("plink_1", metadata(**more))])
        for name, more in {"no id": {"id": "missing"}, "wrong time": {"created": "x"}, "time zero": {"created": 0}, "wrong state": {"active": 1}}.items():
            command(f"link with {name}", [link("plink_1", values, **{"id": "plink_1", **more})] if "id" not in more else [link("plink_1", values) | {"id": None}])
        command("link with wrong metadata", [link("plink_1", "x")])

    paid = payment("plink_1", values)
    reconcile("paid", one, paid)
    reconcile("paid, dry run", one, paid, None, None, "--dry-run")
    reconcile("no session")
    reconcile("pages", [link("plink_0", {}), *one, link("plink_2", metadata("R-2", 1000)), *gone], paid | payment("plink_2", metadata("R-2", 1000)) | payment("plink_9", old))
    for name, number, amount, currency in [
        ("open again", "R-2", 1000, "eur"), ("already paid", "R-3", 1000, "eur"), ("other zone", "R-4", 1000, "usd"), ("three digits", "R-5", 1000, "eur"),
        ("no cents", "R-6", 100000, "jpy"), ("without an invoice", "GONE", 11900, "eur"), ("letters", "Ü <b>/1", 1230, "eur"), ("another sum", "R-1", 11901, "eur"),
        ("another currency", "R-1", 11900, "usd"), ("negative", "R-7", 1000, "eur"),
    ]:
        own = metadata(number, amount, currency)
        reconcile(f"invoice {name}", [link("plink_1", own)], payment("plink_1", own))
        reconcile(f"invoice {name}, not paid", [link("plink_1", own)])
    changes = {
        "session": {
            "open": {"status": "open"}, "unpaid": {"payment_status": "unpaid"}, "other amount": {"amount_total": 5}, "other currency": {"currency": "usd"},
            "no payment": {"payment_intent": None}, "payment as an object": {"payment_intent": {"id": "pi_plink_1", "object": "payment_intent"}},
            "another link": {"payment_link": "x"}, "no link": {"payment_link": None}, "blank link": {"payment_link": " "}, "no metadata": {"metadata": None},
            "other metadata": {"metadata": metadata("R-9")}, "wrong metadata": {"metadata": {}}, "negative": {"amount_total": -1}, "amount as a text": {"amount_total": "11900"},
            "amount with a point": {"amount_total": 11900.0}, "no status": {"status": None}, "no id": {"id": "missing"}, "wrong payment": {"payment_intent": 5},
        },
        "intent": {
            "processing": {"status": "processing", "amount_received": 0}, "less received": {"amount_received": 5}, "nothing received": {"amount_received": 0},
            "other amount": {"amount": 5}, "other currency": {"currency": "usd"}, "no charge": {"latest_charge": None}, "charge as an object": {"latest_charge": {"id": "ch_plink_1"}},
            "another id": {"id": "pi_x"}, "other metadata": {"metadata": metadata("R-9")}, "no metadata": {"metadata": "missing"}, "negative": {"amount_received": -1},
            "wrong charge": {"latest_charge": ""},
        },
        "charge": {
            "not paid": {"paid": False}, "not captured": {"captured": False, "amount_captured": 0}, "captured in part": {"amount_captured": 5}, "refunded": {"refunded": True},
            "refunded in part": {"amount_refunded": 5}, "disputed": {"disputed": True}, "other amount": {"amount": 5}, "other currency": {"currency": "usd"},
            "another payment": {"payment_intent": "pi_x"}, "another id": {"id": "ch_x"}, "no time": {"created": None}, "time zero": {"created": 0},
            "paid as a number": {"paid": 1}, "negative": {"amount_refunded": -1}, "no payment": {"payment_intent": None},
        },
    }
    for part, cases in changes.items():
        for name, change_of in cases.items():
            reconcile(f"{part} {name}", one, payment("plink_1", values, **{part: change_of}))
    reconcile("paid invoice with a refund", [link("plink_1", metadata("R-3", 1000))], payment("plink_1", metadata("R-3", 1000), charge={"refunded": True}))
    reconcile("unknown payment", one, {f"{SESSIONS}/plink_1": paid[f"{SESSIONS}/plink_1"]})
    reconcile("unknown charge", one, {key: value for key, value in paid.items() if not key.startswith(CHARGES)})
    reconcile("payment without JSON", one, paid, {f"GET {INTENTS}/pi_plink_1": [NO_JSON]})
    reconcile("two payments", one, paid | payment("plink_1.2", values))
    reconcile("two payments, one open", one, payment("plink_1.0", values, session={"status": "expired", "payment_status": "unpaid", "payment_intent": None}) | paid)
    reconcile("two links", [*one, link("plink_2", values)], paid)
    reconcile("two links, other sum", [*one, link("plink_2", metadata(amount=5))], paid)

    clean("old link")
    clean("old link, dry run", None, None, None, None, "--dry-run")
    clean("old link, 30 days", None, None, None, {"CLEANUP_GRACE_DAYS": "30"})
    clean("old link, 31 days", None, None, None, {"CLEANUP_GRACE_DAYS": "31"})
    clean("link with an invoice", one)
    clean("links", [*one, *gone, link("plink_8", metadata("A-GONE"), active=False), link("plink_7", metadata("B-GONE"), created=NOW), link("plink 6/ü", metadata("C-GONE"))])
    clean("new link", [link("plink_9", old, created=NOW)])
    clean("link of tomorrow", [link("plink_9", old, created=NOW + DAY)])
    clean("link without a time", [link("plink_9", old, created="missing")])
    clean("link without a state", [link("plink_9", old, active="missing")])
    clean("inactive link", [link("plink_9", old, active=False)])
    clean("two links", [*gone, link("plink_8", old)])
    clean("two links, other sum", [*gone, link("plink_8", metadata("GONE", 5))])
    clean("paid link", None, payment("plink_9", old))
    clean("refunded link", None, payment("plink_9", old, charge={"refunded": True}))
    clean("expired session", None, {f"{SESSIONS}/plink_9": payment("plink_9", old, session=unpaid)[f"{SESSIONS}/plink_9"]})
    clean("open session", None, payment("plink_9", old, session={"status": "open", "payment_status": "unpaid", "payment_intent": None}))
    for status in ("canceled", "requires_payment_method", "processing"):
        intent = {"status": status, "amount_received": 0, "latest_charge": None}
        clean(f"{status} payment", None, payment("plink_9", old, session={**unpaid, "payment_intent": "pi_plink_9"}, intent=intent))
    target = f"GET {LINKS}/plink_9"
    for name, answer in {
        "another id": link("x", old), "no metadata": link("plink_9", None), "wrong metadata": link("plink_9", {}), "other metadata": link("plink_9", metadata("X")),
        "another time": link("plink_9", old, created=5), "no time": link("plink_9", old, created=None), "no state": link("plink_9", old, active=None),
        "already inactive": link("plink_9", old, active=False), "error": error(500), "refused": error(403), "no JSON": NO_JSON,
    }.items():
        clean(f"last look, {name}", None, None, {target: [answer]})
    for name, answer in {"another id": link("x", old), "still active": link("plink_9", old), "no state": link("plink_9", old, active=None), "error": error(429), "no JSON": NO_JSON}.items():
        clean(f"change, {name}", None, None, {f"POST {LINKS}/plink_9": [answer]})
    empty = {"object": "list", "url": LINKS, "has_more": False, "data": []}
    for name, answer in {
        "nothing": empty, "error": error(500), "inactive": empty | {"data": [link("plink_9", old, active=False)]},
        "two links": empty | {"data": [*gone, link("plink_8", old)]},
    }.items():
        clean(f"second list, {name}", None, None, {f"GET {LINKS}": [None, answer]})
    clean("second sessions, error", None, None, {f"GET {SESSIONS}": [None, error(500)]})
    return steps


def prepare(links: list, objects: dict, other: dict, page: int) -> None:
    Stripe.links, Stripe.objects, Stripe.other = copy.deepcopy((links, objects, other))
    Stripe.page, Stripe.requests = page, []


def report(name: str, results: list[list[str]]) -> bool:
    lines = differences(*results)
    print("DIFFERENT" if lines else "same     ", name, results[0][0], len(results[0]), len(Stripe.requests))
    print(*(f"  {line[:300]}\n" for line in lines[: int(os.environ.get("LINES_SHOWN", "14"))]), sep="", end="")
    if os.environ.get("SHOW"):
        print(*(f"    {line}\n" for line in results[0]), sep="", end="")
    return not lines


def main() -> int:
    if sys.argv[1:] == ["files"]:
        make_files()
        return 0
    serve()
    password = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))["boss"]
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    more = pathlib.Path(os.environ["MORE_SETTINGS"]).read_text(encoding="utf-8") if "MORE_SETTINGS" in os.environ else ""
    change(reset + (HERE / "stripe.sql").read_text(encoding="utf-8") + more)
    snapshot()
    sessions = [invoices.Session(address, "boss", password) for address in SERVERS.values()]
    consoles, results = Consoles(), []

    def is_chosen(name: str) -> bool:
        return not sys.argv[1:] or any(part in name.replace(" ", "_") for part in sys.argv[1:])

    first = sql(ROWS)

    def both(name: str, state: tuple, action) -> None:
        answers = []
        for place in range(2):
            # This is slow, and most of the commands change nothing. A new invoice also changes the next id.
            if name.startswith("bill") or sql(ROWS) != first:
                restore()
            prepare(*state)
            lines = action(place)
            answers.append([*lines, *Stripe.requests])
        results.append(report(name, answers))

    with_bills = not sys.argv[1:] or any(part.startswith("bill") for part in sys.argv[1:])
    try:
        if with_bills:
            for session in sessions:
                print("uploaded", invoices.upload(session, "pay.docx", word_file())[0])
        for name, settings, links, other in bills():
            def store(place, settings=settings):
                change(settings or "SELECT 1;")
                return sessions[place].create(1, template=901)

            if is_chosen(f"bill {name}"):
                both(f"bill {name}", (links, {}, other, 100), store)
        if is_chosen("bill preview"):
            both("bill preview", ([], {}, {}, 100), lambda place: sessions[place].preview(1, template=901))
        for name, links, objects, other, settings, command in commands():
            if is_chosen(name):
                page = 1 if name.endswith("pages") or "two" in name else 100
                both(name, (links, objects, other, page), lambda place: consoles.run(place, command, settings) + sql(ROWS).splitlines())
    finally:
        if with_bills:
            sql("DELETE FROM kimai2_invoice_templates;")
            for session in sessions:
                session.api("DELETE", "/api/invoices/documents/pay")
        restore()
        forget()
        change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
