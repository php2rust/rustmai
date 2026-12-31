#!/usr/bin/env python3
"""Compares the sign-in with a provider of OpenID Connect.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' KIMAI_SHELL='docker exec -i kimai sh' \\
        DATA_DIR=... PORT_COMMAND=target/debug/rustmai-with-plugins \\
        OIDC_ISSUER=https://172.18.0.1:1139 OIDC_FILES=/tmp/oidc \\
        python3 plugins/oidc/compare/oidc.py

The script is the provider at `OIDC_ISSUER`, and it starts the port again for
each group of settings. `python3 plugins/oidc/compare/oidc.py files` makes the
certificates in the new directory `OIDC_FILES`. Both programs must trust
`ca.crt` there: copy it to `/usr/local/share/ca-certificates/` of Kimai and
run `update-ca-certificates`, and give the port `SSL_CERT_FILE`.
"""

import base64
import hashlib
import http.server
import json
import os
import pathlib
import re
import shlex
import shutil
import ssl
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402
from sign_in import PORT  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

ISSUER = os.environ["OIDC_ISSUER"]
DIRECTORY = pathlib.Path(os.environ["OIDC_FILES"])
LOG = "/opt/kimai/var/log/oidc.log"
SETTINGS_FILE = "/opt/kimai/.env.local"
START, CALLBACK, FAILED = "/auth/oidc/start", "/auth/oidc/callback", "/auth/oidc/failed"
HOME, LOGIN = "/en/homepage", "/en/login"
SETTINGS = {
    "issuer": ISSUER, "client_id": "client: 1&2", "redirect_uri": f"https://time.example.test/kimai{CALLBACK}",
    "client_auth": "none", "links": {ISSUER: {"subject": 2, "77": 3, "none": 9999, "text": "2", "off": 90}},
}
SCOPES = ["profile", "openid", "custom:scope", "profile"]
BY_EMAIL = {"links": {}, "link_by_verified_email": True}
EMAIL = {"sub": "other", "email": "worker@example.com", "email_verified": True}
ROLES = {"role_map": {"admins": ["ROLE_ADMIN", "ROLE_SUPER_ADMIN"], "leads": ["ROLE_TEAMLEAD"], "7": ["ROLE_X_1"]}}
OTHER = "https://other.example.test"
NOW = object()  # The time of the token; `(NOW, 5)` is five seconds later.

# The settings that stop a sign-in at once.
WRONG_SETTINGS = [
    ("not JSON", "{"), ("a number", "5"), ("a text", '"abc"'), ("empty", "{}"),
    *((f"no {name}", {name: value}) for name in ["issuer", "client_id", "redirect_uri"] for value in [None, "", 5]),
    *((f"address {url}", {"issuer": url}) for url in [
        "http://172.18.0.1:1139", "https://user@example.test", "https://user:x@example.test", "https://example.test/#a",
        "https://example.test/?a", "https://", "example.test", "https://exa mple.test", "https://example.test/a\\b",
        "HTTPS://172.18.0.1:1139"]),
    ("another callback", {"redirect_uri": "https://time.example.test/callback"}),
    ("no callback", {"redirect_uri": "https://time.example.test"}),
    ("scopes as a text", {"scopes": "email"}), ("scopes with names", {"scopes": {"a": "email"}}),
    ("null as scopes", {"scopes": None}), ("a wrong scope", {"scopes": ["a b"]}), ("a quote", {"scopes": ['a"']}),
    ("an empty scope", {"scopes": [""]}), ("a number as a scope", {"scopes": [5]}), ("ä", {"scopes": ["ä"]}),
    ("1 for the address", {"link_by_verified_email": 1}), ("links as a text", {"links": "a"}),
    ("a link as a number", {"links": {ISSUER: 2}}), ("requirements as a text", {"claim_requirements": "a"}),
    ("no label", {"button_label": " \n"}), ("another colour", {"button_variant": "danger"}),
    ("another way", {"client_auth": "private_key_jwt"}), ("no secret", {"client_auth": "client_secret_post"}),
    ("audiences as a text", {"trusted_additional_audiences": "a"}),
    ("an empty audience", {"trusted_additional_audiences": ["a", " "]}),
    ("a role as a text", {"role_map": {"a": "ROLE_ADMIN"}}), ("no roles", {"role_map": {"a": []}}),
    ("a small role", {"role_map": {"a": ["ROLE_admin"]}}), ("a role claim", {"role_claim": 5}),
]
# The settings, and the cases with them: the name, what the provider says about itself, the header of the token, the
# token, the answer with the token, the query of the callback.
GROUPS = [
    ({}, [
        ("a link", {}, {}, {}, {}, {}),
        ("a subject with digits", {}, {}, {"sub": "77"}, {}, {}),
        ("an unknown subject", {}, {}, {"sub": "nobody"}, {}, {}),
        ("a deleted user", {}, {}, {"sub": "none"}, {}, {}),
        ("a text as an id", {}, {}, {"sub": "text"}, {}, {}),
        ("a user who is off", {}, {}, {"sub": "off"}, {}, {}),
        ("the address does not count", {}, {}, EMAIL, {}, {}),
        *((f"subject {value!r}", {}, {}, {"sub": value}, {}, {}) for value in ["", 5, None, "x" * 256]),
        ("another issuer", {}, {}, {"iss": OTHER}, {}, {}),
        *((f"audience {value!r}", {}, {}, {"aud": value}, {}, {}) for value in [
            "other", None, [], ["client: 1&2"], ["client: 1&2", "other"], {"a": "client: 1&2"}, [5, "client: 1&2"]]),
        ("a party", {}, {}, {"azp": "client: 1&2"}, {}, {}),
        ("another party", {}, {}, {"azp": "other"}, {}, {}),
        ("null as the party", {}, {}, {"azp": None}, {}, {}),
        *((f"end {value}", {}, {}, {"exp": value}, {}, {}) for value in [None, "9999999999", 1, (NOW, -1), 9e9]),
        *((f"issued {value}", {}, {}, {"iat": value}, {}, {}) for value in [
            None, "1", (NOW, 50), (NOW, 90), (NOW, -650), (NOW, -700)]),
        *((f"start {value}", {}, {}, {"nbf": value}, {}, {}) for value in [None, 5, (NOW, 50), (NOW, 90), "5"]),
        *((f"nonce {value!r}", {}, {}, {"nonce": value}, {}, {}) for value in ["other", None, 5]),
        ("a right hash", {}, {}, {"at_hash": "right"}, {}, {}),
        ("a wrong hash", {}, {}, {"at_hash": "wrong"}, {}, {}),
        ("a hash without a token", {}, {}, {"at_hash": "right"}, {"access_token": None}, {}),
        ("null as the hash", {}, {}, {"at_hash": None}, {}, {}),
        *((f"algorithm {value}", {}, {"alg": value}, {}, {}, {}) for value in ["none", "HS256", "RS512", None]),
        ("critical", {}, {"crit": ["x"]}, {}, {}, {}),
        *((f"key {value!r}", {}, {"kid": value}, {}, {}, {}) for value in ["", None, 5, "unknown", "two", "mac",
            "encrypt", "RS512", "wrap", "verify", "short", "small", "bad", "no number", "other"]),
        ("a wrong signature", {}, {}, {}, {"tail": "AAAA"}, {}),
        ("a signature with padding", {}, {}, {}, {"tail": "=="}, {}),
        ("a part more", {}, {}, {}, {"tail": ".a"}, {}),
        *((f"token {value!r:.12}", {}, {}, {}, {"id_token": value}, {}) for value in [
            None, 5, "", "a", "a.b.c", "..", "x" * 33000]),
        ("an error with a token", {}, {}, {}, {"error": "x"}, {}),
        *((f"status {value}", {}, {}, {}, {"status": value}, {}) for value in [201, 302, 400, 500]),
        *((f"answer {value!r:.12}", {}, {}, {}, {"text": value}, {}) for value in ["", "x", "5", "[]", "x" * 270000]),
        ("no code", {}, {}, {}, {}, {"code": None}), ("an empty code", {}, {}, {}, {}, {"code": ""}),
        ("a code with signs", {}, {}, {}, {}, {"code": "ä &+%"}),
        ("an error", {}, {}, {}, {}, {"error": "access_denied"}), ("no state", {}, {}, {}, {}, {"state": None}),
        ("another state", {}, {}, {}, {}, {"state": "x"}), ("no issuer", {}, {}, {}, {}, {"iss": None}),
        ("another issuer in the query", {}, {}, {}, {}, {"iss": OTHER}),
        ("an issuer is wanted", {"authorization_response_iss_parameter_supported": True}, {}, {}, {}, {"iss": None}),
        ("an issuer is there", {"authorization_response_iss_parameter_supported": True}, {}, {}, {}, {}),
    ]),
    ({"client_auth": "client_secret_basic", "scopes": SCOPES, "trusted_additional_audiences": ["project"]}, [
        ("a secret in the header", {}, {}, {}, {}, {}),
        ("a second audience", {}, {}, {"aud": ["client: 1&2", "project"], "azp": "client: 1&2"}, {}, {}),
        ("a second audience without a party", {}, {}, {"aud": ["client: 1&2", "project"]}, {}, {}),
        ("only the second audience", {}, {}, {"aud": ["project"]}, {}, {}),
        ("a third audience", {}, {}, {"aud": ["client: 1&2", "project", "x"], "azp": "client: 1&2"}, {}, {}),
    ]),
    ({"client_auth": "client_secret_post", **BY_EMAIL}, [
        ("an address", {}, {}, EMAIL, {}, {}),
        ("an address of a user who is off", {}, {}, EMAIL | {"email": "off@example.com"}, {}, {}),
        *((f"address {value!r}", {}, {}, EMAIL | {"email": value}, {}, {}) for value in [
            "Worker@example.com", "nobody@example.com", "x", None, 5]),
        *((f"checked {value!r}", {}, {}, EMAIL | {"email_verified": value}, {}, {}) for value in ["true", 1, None, False]),
    ]),
    ({"link_by_verified_email": True}, [
        ("the address of a linked user", {}, {}, EMAIL, {}, {}),
        ("a link counts more", {}, {}, EMAIL | {"sub": "77"}, {}, {}),
        ("a link to nobody", {}, {}, EMAIL | {"sub": "none"}, {}, {}),
        ("a free address", {}, {}, EMAIL | {"email": "boss@example.com"}, {}, {}),
    ]),
    ({"claim_requirements": {"tenant": "a", "level": 1, "list": [1, "b"]}}, [
        ("the wanted claims", {}, {}, {"tenant": "a", "level": 1, "list": [1, "b"]}, {}, {}),
        ("a text as a number", {}, {}, {"tenant": "a", "level": "1", "list": [1, "b"]}, {}, {}),
        ("a claim less", {}, {}, {"tenant": "a", "level": 1}, {}, {}),
        ("another list", {}, {}, {"tenant": "a", "level": 1, "list": ["b", 1]}, {}, {}),
    ]),
    ({**ROLES, "links": {ISSUER: {"subject": 2, "lead": 3, "boss": 1}}}, [
        *((f"{user} with {groups!r}", {}, {}, {"sub": user, "groups": groups}, {}, {}) for user, groups in [
            ("subject", ["leads"]), ("subject", "leads"), ("subject", []), ("subject", ["none"]), ("subject", {"a": "leads"}),
            ("subject", ["7"]), ("subject", [7]), ("lead", ["leads"]), ("lead", ["admins"]), ("lead", ["x", "leads"]),
            ("boss", ["leads"]), ("boss", ["admins"]), ("boss", "admins")]),
        ("no groups", {}, {}, {}, {}, {}),
    ]),
    ({**ROLES, "role_claim": "roles"}, [("another claim", {}, {}, {"roles": ["leads"]}, {}, {})]),
]
# What the provider says about itself for the start of a sign-in.
PROVIDERS = [
    ("another issuer", {"issuer": OTHER}), ("no issuer", {"issuer": None}), ("no keys", {"jwks_uri": None}),
    ("another server", {"token_endpoint": f"{OTHER}/token"}), ("no HTTPS", {"jwks_uri": "http://172.18.0.1:1139/keys"}),
    ("another port", {"authorization_endpoint": "https://172.18.0.1/authorize"}),
    ("an address with a query", {"authorization_endpoint": f"{ISSUER}/authorize?a=b"}),
    ("a list", {"token_endpoint": ["a"]}), ("status 404", {"status": 404}), ("a redirect", {"status": 302}),
    ("no JSON", {"text": "<p>"}), ("a large answer", {"text": json.dumps({"a": "x" * 300000})}),
]


def encode(content):
    return base64.urlsafe_b64encode(content).rstrip(b"=").decode()


def openssl(*arguments, content=None):
    return subprocess.run(["openssl", *map(str, arguments)], input=content, check=True, capture_output=True).stdout


def make_files():
    """The certificate of an authority, that of the provider, and the keys for the tokens."""
    DIRECTORY.mkdir()
    ca, key = DIRECTORY / "ca.crt", DIRECTORY / "ca.key"
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", ca, "-days", 30, "-subj", "/CN=Compare CA")
    request = openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", DIRECTORY / "provider.key", "-subj", "/CN=provider")
    host = urllib.parse.urlsplit(ISSUER).hostname
    (DIRECTORY / "names").write_text(f"subjectAltName=IP:{host}\nbasicConstraints=CA:FALSE\n", encoding="utf-8")
    openssl("x509", "-req", "-CA", ca, "-CAkey", key, "-out", DIRECTORY / "provider.crt", "-days", 30,
            "-extfile", DIRECTORY / "names", content=request)
    for name, bits in [("key", 2048), ("other", 3072), ("small", 1024)]:
        openssl("genrsa", "-out", DIRECTORY / f"{name}.pem", bits)


def public(name):
    """The numbers of a key."""
    modulus = openssl("rsa", "-in", DIRECTORY / f"{name}.pem", "-noout", "-modulus").decode().strip().split("=")[1]
    return {"kty": "RSA", "n": encode(bytes.fromhex(modulus)), "e": "AQAB"}


def keys():
    """The keys of the provider, some of which a program must not use."""
    key = public("key")
    return ["x", {"kid": "key", **key}, {"kid": "two", **key}, {"kid": "two", **key}, {"kid": "mac", **key, "kty": "oct"},
            {"kid": "encrypt", **key, "use": "enc"}, {"kid": "RS512", **key, "alg": "RS512"},
            {"kid": "wrap", **key, "key_ops": ["wrapKey"]},
            {"kid": "verify", **key, "use": "sig", "alg": "RS256", "key_ops": ["verify"]},
            {"kid": "short", **key, "n": "AQAB"}, {"kid": "small", **public("small")}, {"kid": "bad", **key, "n": "a*"},
            {"kid": "no number", "kty": "RSA", "n": key["n"]}, {"kid": "other", **public("other")}]


class Provider:
    """What the provider answers now, and the requests that it got."""

    def __init__(self):
        self.metadata, self.header, self.claims, self.answer = {}, {}, {}, {}
        self.nonce, self.keys, self.requests = "", keys(), []

    def token(self):
        now = int(time.time())
        access = self.answer.get("access_token", "access")
        claims = {"iss": ISSUER, "sub": "subject", "aud": "client: 1&2", "nonce": self.nonce, "iat": now, "exp": now + 300}
        claims |= {name: now + value[1] if isinstance(value, tuple) else value for name, value in self.claims.items()}
        if claims.get("at_hash") == "right":
            claims["at_hash"] = encode(hashlib.sha256((access or "access").encode()).digest()[:16])
        header = {"alg": "RS256", "kid": "key"} | self.header
        text = ".".join(encode(json.dumps(part).encode()) for part in [header, claims])
        signature = openssl("dgst", "-sha256", "-sign", DIRECTORY / "key.pem", content=text.encode())
        answer = {"id_token": f"{text}.{encode(signature)}{self.answer.get('tail', '')}", "access_token": access}
        return answer | {name: value for name, value in self.answer.items() if name in ["id_token", "error"]}

    def respond(self, path):
        """The status and the answer for a path."""
        if path == "/token":
            return self.answer.get("status", 200), self.answer.get("text") or (
                "" if "text" in self.answer else json.dumps(self.token()))
        if path == "/keys":
            return 200, json.dumps({"keys": self.keys})
        about = {"issuer": ISSUER, "authorization_endpoint": f"{ISSUER}/authorize", "token_endpoint": f"{ISSUER}/token",
                 "jwks_uri": f"{ISSUER}/keys"} | self.metadata
        return about.pop("status", 200), about.pop("text", None) or json.dumps(about)


PROVIDER = Provider() if DIRECTORY.is_dir() else None


class Handler(http.server.BaseHTTPRequestHandler):
    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0))).decode()
        PROVIDER.requests.append((self.command, self.path, self.headers.get("Authorization"), self.headers.get("Accept"),
                                  self.headers.get("Content-Type"), body))
        status, text = PROVIDER.respond(self.path)
        self.send_response(status)
        if status == 302:
            self.send_header("Location", f"{ISSUER}/elsewhere")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text.encode())

    do_GET = do_POST = answer

    def log_message(self, *_):
        pass


def kimai(command, content=""):
    """Runs a command in the container of Kimai."""
    marker = "END_OF_CONTENT"
    script = f"{command} <<'{marker}'\n{content}\n{marker}\n"
    return subprocess.run(shlex.split(os.environ["KIMAI_SHELL"]), input=script, text=True, check=True, capture_output=True).stdout


class Servers:
    """Both programs with the same settings."""

    def __init__(self):
        self.process, self.log = None, DIRECTORY / "port.log"

    def start(self, settings, secret="s: ä&", enabled="1"):
        text = settings if isinstance(settings, str) else json.dumps(settings, ensure_ascii=False)
        text = text.replace("'", "\\u0027")
        values = {"KIMAI_OIDC_ENABLED": enabled, "KIMAI_OIDC_CONFIG": text, "KIMAI_OIDC_CLIENT_SECRET": secret}
        kimai(f"cat > {SETTINGS_FILE}", "\n".join(f"{name}='{value}'" for name, value in values.items()))
        self.stop()
        with self.log.open("w") as log:
            self.process = subprocess.Popen(shlex.split(os.environ["PORT_COMMAND"]), env=os.environ | values, stdout=log,
                                            stderr=subprocess.STDOUT)
        for _ in range(100):
            try:
                urllib.request.urlopen(f"{PORT}/en/login").close()
                return
            except OSError:
                time.sleep(0.1)
        raise RuntimeError("The port does not start.")

    def stop(self):
        if self.process:
            self.process.terminate()
            self.process.wait()

    def reasons(self):
        """The reasons in the log of each program."""
        first = re.findall(r'"reason":"([^"]*)"', kimai(f"cat {LOG} 2>/dev/null || true; rm -f {LOG}; true"))
        second = re.findall(r"Kimai OIDC \w+ failed\. (.*)", self.log.read_text(encoding="utf-8"))
        if not os.environ.get("RUST_LOG", "").startswith("debug"):
            self.log.write_text("", encoding="utf-8")
        return first, second


class OidcComparison(TwoFactorComparison):
    """Also compares the reasons and what the provider got."""

    def __init__(self, servers):
        super().__init__()
        self.servers = servers

    def view(self, client, answer):
        text = super().view(client, answer)
        return re.sub(r"\b(state|nonce|code_challenge)=[\w-]{43}(?=&)", r"\1=RANDOM", text)

    def both(self, name, clients, method, path, forms=(None, None), headers=None):
        paths = path if isinstance(path, tuple) else (path, path)
        answers, requests = [], []
        for client, own_path, own in zip(clients, paths, NONCES if path is not START else ("", "")):
            PROVIDER.requests, PROVIDER.nonce = [], own
            answers.append(client.request(method, own_path, None, headers))
            requests.append([re.sub(r"(code_verifier=)[\w-]{43}\b", r"\1RANDOM", str(request)) for request in PROVIDER.requests])
        self.check(name, clients, answers)
        first, second = self.servers.reasons()
        if (first, requests[0]) != (second, requests[1]):
            self.failed.append(f"{name}: {first} {second} {requests if requests[0] != requests[1] else ''}")
        if os.environ.get("SHOW"):
            print(name, answers[0][0], dict(answers[0][1]).get("Location", "")[:60], first, len(requests[0]))
        return answers


NONCES = ["", ""]


def query_of(answer):
    location = dict((name.lower(), value) for name, value in answer[1]).get("location", "")
    return dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(location).query))


def forget_attempts():
    """No program refuses a sign-in because of the failed ones before it."""
    subprocess.run(os.environ["CLEAR_CACHE"], shell=True, check=True)
    shutil.rmtree(pathlib.Path(os.environ["DATA_DIR"]) / "cache", ignore_errors=True)


def sign_in(comparison, accounts, case):
    """One sign-in from the start to the first page."""
    forget_attempts()
    name, metadata, header, claims, answer, query = case
    PROVIDER.metadata, PROVIDER.header, PROVIDER.claims, PROVIDER.answer = metadata, header, claims, answer
    flow = Flow(comparison, name, accounts)
    sent = [query_of(answer) for answer in flow.get(START, "start")]
    NONCES[:] = [values.get("nonce", "") for values in sent]
    paths = []
    for values in sent:
        own = {"state": values.get("state", ""), "code": "code-1", "iss": ISSUER} | query
        paths.append(f"{CALLBACK}?{urllib.parse.urlencode({key: value for key, value in own.items() if value is not None})}")
    flow.get(tuple(paths), "callback")
    return flow, tuple(paths)


def main():
    if sys.argv[1:] == ["files"]:
        return make_files()
    server = http.server.ThreadingHTTPServer(("0.0.0.0", urllib.parse.urlsplit(ISSUER).port), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(DIRECTORY / "provider.crt", DIRECTORY / "provider.key")
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8")
           + "UPDATE kimai2_timesheet SET end_time = start_time WHERE end_time IS NULL;"
           + "INSERT INTO kimai2_users (id, username, email, password, enabled, roles, system_account) "
             "VALUES (90, 'gone', 'off@example.com', 'x', 0, '[]', 0);")
    servers = Servers()
    comparison = OidcComparison(servers)
    try:
        run(comparison, servers, accounts)
    finally:
        servers.stop()
        kimai(f"rm -f {SETTINGS_FILE} {LOG}; true")
        change("DELETE FROM kimai2_users WHERE id = 90;")
    return comparison.report()


def run(comparison, servers, accounts):
    wanted = sys.argv[1:] or ["pages", "settings", "providers", "groups"]
    if "start" in wanted:
        servers.start(SETTINGS)
        sign_in(comparison, accounts, ("start", {}, {}, {}, {}, {}))[0].get(HOME)
    if "pages" in wanted:
        for enabled in ["0", "true", "no"]:
            servers.start(SETTINGS, enabled=enabled)
            for path in [LOGIN, START, CALLBACK, FAILED, "/auth/oidc/login.js"]:
                Flow(comparison, f"enabled {enabled}", accounts).get(path)
        servers.start(SETTINGS | {"button_label": "<Ä> \"'&", "button_variant": "primary"})
        for language in ["en", "fr", "de"]:
            flow = Flow(comparison, "guest", accounts)
            flow.get(f"/{language}/login")
            flow.get(FAILED, f"failed in {language}", {"Accept-Language": language})
        flow.get(CALLBACK)
        flow.step("POST", "POST", CALLBACK)
    if "settings" in wanted:
        for name, settings in WRONG_SETTINGS:
            servers.start(settings if isinstance(settings, str) else SETTINGS | settings, secret="")
            flow = Flow(comparison, name, accounts)
            flow.get(LOGIN)
            flow.get(START)
            flow.get(f"{CALLBACK}?state=a&code=b", "callback")
    if "providers" in wanted:
        servers.start(SETTINGS)
        for name, metadata in PROVIDERS:
            PROVIDER.metadata = metadata
            Flow(comparison, name, accounts).get(START)
    if "groups" in wanted:
        for settings, cases in GROUPS:
            servers.start(SETTINGS | settings)
            for case in cases:
                flow, paths = sign_in(comparison, accounts, case)
                flow.get(HOME)
            flow.get(paths, "the callback again")
            flow.get(LOGIN)
        two_factor(comparison, servers, accounts)


def two_factor(comparison, servers, accounts):
    """The user needs the code of the app too."""
    servers.start(SETTINGS)
    flow = Flow(comparison, "two factors", accounts)
    flow.use_new_secret()
    flow, _ = sign_in(comparison, accounts, ("two factors", {}, {}, {}, {}, {}))
    flow.get(HOME)
    flow.get("/en/auth/2fa")
    flow.get("/en/timesheet/")
    change("UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL WHERE username = 'worker';")


if __name__ == "__main__":
    sys.exit(main())
