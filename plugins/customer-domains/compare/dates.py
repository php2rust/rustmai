#!/usr/bin/env python3
"""Compares what the plugin reads, shows and writes.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        REGISTRY=172.18.0.1:8099 MAIL_SERVERS=172.18.0.1:1031,127.0.0.1:1032 \\
        REFERENCE_CONSOLE='docker exec -i ... php /opt/kimai/bin/console' \\
        REFERENCE_SHELL='docker exec -i ... sh' PORT_CONSOLE='target/debug/rustmai-with-plugins' \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/customer-domains/compare/dates.py [CASE ...]

The script is the registry of the domains, at the address in `REGISTRY`, and
the server of the certificates, at port 443 of the same host. Give each server
the variable `CUSTOMER_DOMAINS_REGISTRIES=http://REGISTRY/dns.json`, and put the
names of `HOSTS` with this host in the file `/etc/hosts` of both computers. It
needs `openssl`. Each case has some steps: a command, a page, the button, or a
change of the database, of the registry or of the kept file. The script compares
the answers, the mails, the questions to the registry and the kept file. See
`compare/console.py` for the other variables. Use only a test database.
"""

import http.server
import json
import os
import pathlib
import re
import shlex
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from mails import MailServer, text_of  # noqa: E402
from scenarios import FILES, SERVERS, change, differences, plain, sign_in, sql  # noqa: E402

DAY = 86400
KEPT = "customer-domains.json"
TOKEN = re.compile(r'name="_token" value="([^"]*)"')
PAGE = "/en/customer-domains"
BUTTON = "press the button"
CHECK = "kimai:customer-domains:check"
# The days left of the domains, and the names that a registry knows without a date.
DOMAINS = {"example.com": 5, "example.net": 29, "example.org": 200, "example.co.uk": -3, "xn--bcher-kva.com": 14}
NO_DATE = ("nodate.com", "co.uk")
# The days left of the certificates.
HOSTS = {"example.com": 90, "www.example.com": 6, "example.net": -10, "shop.example.co.uk": 1, "xn--bcher-kva.com": 400}
TIMES = re.compile(r'"(checked|listed)": [1-9]\d*')
MOMENT = re.compile(r"\d+/\d+/\d+,?\s\d+:\d\d\s[AP]M|\d\d\.\d\d\.\d{2,4},?\s\d\d:\d\d")
CUSTOMERS = """
UPDATE kimai2_customers SET homepage = 'https://www.example.com/a?b' WHERE id = 1;
UPDATE kimai2_customers SET homepage = NULL WHERE id = 2;
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, billable, homepage) VALUES
  (50, 'Müller & <b>', 1, 'DE', 'EUR', 'Europe/Berlin', 1, 'EXAMPLE.net.'),
  (51, 'Hidden', 0, 'DE', 'EUR', 'Europe/Berlin', 1, 'https://example.org'),
  (52, 'No date', 1, 'DE', 'EUR', 'Europe/Berlin', 1, 'http://localhost:8080'),
  (53, 'Shared', 1, 'DE', 'EUR', 'Europe/Berlin', 1, 'example.com');
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES
  (1, 'customer_domains', 'example.com;shop.example.co.uk، 192.168.1.1 intranet.local', 0),
  (52, 'customer_domains', 'http://user:pw@nodate.com:81/x, bücher.com BÜCHER.com unknown.com x.unregistered -bad-.com ftp://', 0);
"""
MAILS = """
INSERT INTO kimai2_configuration (name, value) VALUES
  ('customer_domains.email', 'one@example.test; two@example.test,x ');
"""
LEAD = """
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT id, 'view_customer_domains', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_teams (id, name) VALUES (1, 'A');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT id, 1, 1 FROM kimai2_users WHERE username = 'lead';
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (50, 1);
INSERT INTO kimai2_teams (id, name) VALUES (2, 'B');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 2);
"""


def setting(name, value):
    return ("REPLACE INTO kimai2_configuration (name, value) VALUES "
            f"('customer_domains.{name}', {'NULL' if value is None else repr(value)});")


def days(**changes):
    """Other days left of the domains; the name has `_` in place of a dot."""
    return {name.replace("_", "."): value for name, value in changes.items()}


def older(kept):
    """The file as if it was written eight days ago."""
    for part in ("domains", "addresses"):
        for entry in dict(kept[part]).values():
            entry["checked"] -= 8 * DAY
    return kept


def next_day(kept):
    for part in ("domains", "addresses"):
        for entry in dict(kept[part]).values():
            entry["checked"] -= DAY
    return kept


def broken(_):
    return {"domains": 5, "other": 1}


def details(customer):
    return f"/en/admin/customer/{customer}/details"


PAGES = [("boss", PAGE), ("lead", PAGE), ("worker", PAGE), ("boss", details(1)), ("lead", details(50))]
# The changes of the database and the steps.
CASES = {
    "daily": (CUSTOMERS + MAILS, [
        *PAGES, [CHECK], *PAGES, ("boss", "/de/customer-domains"), [CHECK], next_day, [CHECK], days(example_com=3), next_day, [CHECK],
        days(example_net=370), older, [CHECK], ("boss", PAGE), [CHECK, "--all"]]),
    "no address": (CUSTOMERS, [[CHECK], ("boss", PAGE), setting("email", "one@example.test"), [CHECK], [CHECK]]),
    "wrong address": (CUSTOMERS + setting("email", "x, y@z"), [[CHECK], ("boss", PAGE)]),
    "refused": (CUSTOMERS + setting("email", "refused@example.test"), [
        [CHECK], setting("email", "one@example.test"), [CHECK]]),
    "other days": (CUSTOMERS + MAILS + setting("domain_days", "400;x 30 30,1000 0") + setting("certificate_days", None), [
        [CHECK], ("boss", PAGE)]),
    "a language": (CUSTOMERS + MAILS + "REPLACE INTO kimai2_configuration (name, value) VALUES ('defaults.user.language', 'de');", [
        [CHECK]]),
    "no registry": (CUSTOMERS + MAILS, [{"": 500}, [CHECK], ("boss", PAGE), {"": 200}, older, [CHECK], {"domain": 503}, older,
                                        [CHECK], ("boss", PAGE)]),
    "a wrong list": (CUSTOMERS, [{"": 404}, [CHECK], ("boss", PAGE)]),
    "button": (CUSTOMERS, [("boss", BUTTON), ("boss", PAGE), ("boss", BUTTON), ("worker", BUTTON), older, ("boss", BUTTON)]),
    "button of a team lead": (CUSTOMERS + LEAD, [("lead", PAGE), ("lead", BUTTON), ("lead", PAGE), ("lead", details(50)), ("boss", PAGE)]),
    "fewer customers": (CUSTOMERS + MAILS, [
        [CHECK], "UPDATE kimai2_customers SET visible = 0 WHERE id IN (1, 53);", [CHECK], ("boss", PAGE)]),
    # Kimai's command fails here; the port reads the dates again.
    "a broken file": (CUSTOMERS, [[CHECK], broken, ("boss", PAGE)]),
    "no customers": ("UPDATE kimai2_customers SET homepage = NULL;", [("boss", PAGE), ("boss", details(1)), [CHECK]]),
}


class Registry(http.server.ThreadingHTTPServer):
    """A registry that keeps the questions."""

    def __init__(self, address: str):
        host, port = address.rsplit(":", 1)
        super().__init__(("", int(port)), Question)
        self.address = address
        threading.Thread(target=self.serve_forever, daemon=True).start()
        self.reset()

    def reset(self) -> None:
        self.questions: list[str] = []
        self.days = dict(DOMAINS)
        self.status: dict[str, int] = {}


class Question(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        server = self.server
        name = self.path.rsplit("/", 1)[-1]
        server.questions.append(f"{self.path} {self.headers['Accept']}")
        status = server.status.get("domain" if "/domain/" in self.path else "", 200)
        if self.path == "/dns.json":
            address = f"http://{server.address}"
            body = {"services": [[["COM", "net"], [f"{address}/", "ftp://x"]], [["org", "uk"], [address]], [["none"], []], 5]}
        elif name in server.days:
            # The last second of a day, so that one day always gives the same answer.
            end = (time.time() // DAY + server.days[name] + 1) * DAY - 1
            body = {"objectClassName": "domain", "events": [
                {"eventAction": "registration", "eventDate": "2007-10-09T18:20:50Z"}, 7,
                {"eventAction": "expiration", "eventDate": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(end))}]}
        elif name in NO_DATE:
            body = {"objectClassName": "domain", "events": []}
        else:
            status, body = 404 if status == 200 else status, {"errorCode": 404}
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/rdap+json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


AUTHORITY = """
[ca]
default_ca = own
[own]
database = {directory}/index.txt
new_certs_dir = {directory}
default_md = sha256
policy = names
rand_serial = yes
unique_subject = no
[names]
commonName = supplied
"""


def openssl(*command) -> None:
    subprocess.run(["openssl", *command], check=True, capture_output=True)


def certificate(directory: pathlib.Path, left: int) -> ssl.SSLContext:
    """A certificate for a wrong name that ends with the last second of a day."""
    today = time.time() // DAY * DAY
    start, end = (time.strftime("%Y%m%d%H%M%SZ", time.gmtime(when)) for when in (today - 1000 * DAY, today + (left + 1) * DAY - 1))
    key, request, signed = (str(directory / name) for name in ("key.pem", "request.pem", "signed.pem"))
    openssl("req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", key, "-out", request, "-subj", "/CN=wrong")
    openssl("ca", "-batch", "-selfsign", "-config", str(directory / "ca.cnf"), "-keyfile", key, "-in", request, "-out", signed, "-notext",
            "-startdate", start, "-enddate", end)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(signed, key)
    return context


def without_name(mail: str) -> str:
    """The mail without the name of the program, which is not that of Kimai."""
    return re.sub(r"^From: (Kimai|Rustmai) ", "From: ", mail, flags=re.MULTILINE)


def serve_certificates(host: str) -> None:
    """Answers at port 443 with a certificate for each name."""
    with tempfile.TemporaryDirectory() as name:
        directory = pathlib.Path(name)
        (directory / "ca.cnf").write_text(AUTHORITY.format(directory=directory), encoding="utf-8")
        (directory / "index.txt").touch()
        contexts = {name: certificate(directory, left) for name, left in HOSTS.items()}

    def choose(connection, name, _):
        connection.context = contexts[name]

    first = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    first.sni_callback = choose
    server = http.server.ThreadingHTTPServer((host, 443), http.server.BaseHTTPRequestHandler)
    server.daemon_threads = True
    server.handle_error = lambda *_: None
    plain_socket = server.socket

    def accept():
        connection, address = plain_socket.accept()
        connection.settimeout(5)
        return first.wrap_socket(connection, server_side=True, do_handshake_on_connect=False), address

    server.get_request = accept
    threading.Thread(target=server.serve_forever, daemon=True).start()


class Site:
    """One of the two servers."""

    def __init__(self, name: str, console: str, shell: str, directory: str, mails: MailServer, registry: Registry):
        self.address = SERVERS[name]
        self.console = shlex.split(console)
        self.shell = shlex.split(shell)
        self.file = f"{directory}/{KEPT}"
        self.mails = mails
        self.registry = registry
        self.users: dict[str, object] = {}

    def execute(self, script: str, text: str = "") -> str:
        command = [*self.shell, "-c", script]
        return subprocess.run(command, input=text, capture_output=True, text=True, check=False).stdout

    def answer(self, user: str, path: str, data: bytes | None = None) -> list[str]:
        if user not in self.users:
            accounts = dict(entry.split(":", 1) for entry in os.environ["COMPARE_USERS"].split(","))
            self.users[user] = sign_in(self.address, user, accounts[user])
        try:
            answer = self.users[user].open(self.address + path, data)
        except OSError as error:
            answer = error
        self.page = answer.read().decode()
        target = (answer.headers.get("Location") or "").replace(self.address, "")
        return [f"{answer.status} {target}", *plain(MOMENT.sub("MOMENT", TOKEN.sub("", self.page)))]

    def step(self, step) -> list[str]:
        """What one step does."""
        if isinstance(step, str):
            change(step)
            return []
        if isinstance(step, dict):
            for name, value in step.items():
                (self.registry.days if "." in name else self.registry.status)[name] = value
            return []
        if callable(step):
            self.execute(f"cat > {self.file}", json.dumps(step(json.loads(self.execute(f"cat {self.file}")))))
            return []
        if isinstance(step, list):
            result = subprocess.run([*self.console, *step, "--no-ansi"], capture_output=True, text=True, check=False)
            lines = re.sub(r"[ -]{2,}", "  ", result.stdout).splitlines()
            return [f"exit code {result.returncode}", *(line.strip() for line in lines if line.strip() and "[20" not in line[:8])]
        user, path = step
        if path != BUTTON:
            return self.answer(user, path)
        self.answer(user, PAGE)
        token = TOKEN.search(self.page)
        data = urllib.parse.urlencode({"_token": token[1] if token else "x"}).encode()
        return [*self.answer(user, f"{PAGE}/check", data), *self.answer(user, PAGE)]

    def run(self, steps) -> list[list[str]]:
        self.registry.reset()
        self.users.clear()
        self.execute(f"rm -f {self.file}")
        results = []
        for step in steps:
            self.mails.mails.clear()
            self.registry.questions.clear()
            result = self.step(step)
            mails = [line for mail in self.mails.mails for line in without_name(text_of(mail, self.address)).splitlines()]
            kept = TIMES.sub(r'"\1": TIME', self.execute(f"cat {self.file}"))
            results.append([*result, *self.registry.questions, *mails, *kept.splitlines()])
        self.execute(f"rm -f {self.file}")
        return results


def main() -> int:
    registry = Registry(os.environ["REGISTRY"])
    host = os.environ["REGISTRY"].rsplit(":", 1)[0]
    mails = [MailServer(address) for address in os.environ["MAIL_SERVERS"].split(",")]
    sites = [
        Site("Kimai", os.environ["REFERENCE_CONSOLE"], os.environ["REFERENCE_SHELL"], "/opt/kimai/var/data", mails[0], registry),
        Site("port", os.environ["PORT_CONSOLE"], "sh", os.environ["DATA_DIR"], mails[1], registry),
    ]
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    results = []
    serve_certificates(host)
    for name, (settings, steps) in CASES.items():
        if sys.argv[1:] and name not in sys.argv[1:]:
            continue
        answers = []
        for site in sites:
            change(reset + settings)
            answers.append(site.run(steps))
        change(reset + "DELETE FROM kimai2_customers WHERE id >= 50; UPDATE kimai2_customers SET homepage = NULL;")
        for number, (one, other) in enumerate(zip(*answers, strict=True), 1):
            if os.environ.get("SHOW"):
                print(f"== {name} {number}", *one, sep="\n")
            lines = differences(one, other)
            if lines:
                print(f"DIFFERENT {name} {number}", *[line[:300] for line in lines[:int(os.environ.get("LINES_SHOWN", "16"))]], sep="\n  ")
            results.append(not lines)
    print(f"{results.count(True)} of {len(results)} steps are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
