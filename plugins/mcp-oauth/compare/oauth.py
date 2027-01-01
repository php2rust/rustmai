#!/usr/bin/env python3
"""Goes from the question to the user to the tokens, and compares each answer.

    DATABASE_SHELL='mariadb ... kimai' MORE_TABLES=... COMPARE_PASSWORD=... \
        python3 plugins/mcp-oauth/compare/oauth.py

Codes and tokens are random, so the script writes only their kind. It does all
steps four times: each server makes the codes, and each server takes them. This
shows that the codes and the tokens of the PHP plugin stay valid. See `api.py`
for the variables. Use only a test database.
"""

import base64
import datetime
import hashlib
import json
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

from forms import ROWS, forget, restore, snapshot  # noqa: E402
from scenarios import SERVERS, NoRedirect, change, sign_in, sql  # noqa: E402

RESET = HERE.parents[2] / "compare/scenarios/reset.sql"
ADDRESS = "https://client.example.com/cb"
VERIFIER = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
SECRET = "secret+:ü%"
TOKEN = re.compile(r'name="_token" value="([^"]+)"')
# The random texts, and the seconds until the end of a token.
RANDOM = [(re.compile(r"def50200[0-9a-f]{100,}"), "ENCRYPTED"), (re.compile(r"\b[0-9a-f]{80}\b"), "RANDOM80"),
          (re.compile(r"\b[0-9a-f]{48}\b"), "SECRET"), (re.compile(r"kimai_[0-9a-f]{24}\b"), "kimai_ID"),
          (re.compile(r"\$2y\$12\$[./A-Za-z0-9]{53}"), "HASH"), (re.compile(r'(?<=expires_in)(\\?":)3(600|59\d)\b'), r"\g<1>3600")]
TIME = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d")
HEADERS = ("content-type", "cache-control", "pragma", "www-authenticate", "location")


def without_random(text: str) -> str:
    for expression, name in RANDOM:
        text = expression.sub(name, text)
    return text


def from_start(text: str, start: datetime.datetime) -> str:
    """Times in the future as the minutes since the start, in steps of five."""
    def minutes(match: re.Match) -> str:
        time = datetime.datetime.fromisoformat(f"{match[0]}+00:00")
        steps = (time - start) // datetime.timedelta(minutes=5)
        # The data of the test have a year that is far away.
        return f"+{steps * 5} min" if 0 < steps and time.year < 9000 else match[0]
    return TIME.sub(minutes, text)


class Steps:
    """The answers of one way through all steps."""

    def __init__(self, maker: str, taker: str):
        self.maker, self.taker, self.answers = maker, taker, []
        self.user = sign_in(maker, "boss", os.environ["COMPARE_PASSWORD"])
        self.other = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect)

    def send(self, name: str, opener, url: str, data=None, **headers) -> tuple[dict, str]:
        """Sends a request and keeps its answer."""
        if isinstance(data, dict):
            data = urllib.parse.urlencode(data).encode()
        headers = {key.replace("_", "-"): value for key, value in headers.items()}
        try:
            answer = opener.open(urllib.request.Request(url, data, headers))
        except urllib.error.HTTPError as error:
            answer = error
        body = answer.read().decode()
        kept = {key: answer.headers.get(key) for key in HEADERS}
        shown = body if len(body) < 5000 else ""
        address = url.split("/", 3)[:3]
        text = json.dumps([answer.status, kept, shown], ensure_ascii=False).replace("/".join(address), "")
        self.answers.append((name, without_random(text)))
        return kept, body

    def code(self, name: str, client: str, address: str = ADDRESS, **more) -> str:
        """The user lets the client in, which gives a code."""
        challenge = base64.urlsafe_b64encode(hashlib.sha256(VERIFIER.encode()).digest()).decode().rstrip("=")
        fields = {"client_id": client, "response_type": "code", "redirect_uri": address,
                  "code_challenge": challenge, "code_challenge_method": "S256", **more}
        url = f"{self.maker}/oauth/authorize"
        page = self.user.open(f"{url}?{urllib.parse.urlencode(fields)}").read().decode()
        fields |= {"_token": TOKEN.search(page)[1], "decision": "approve"}
        kept, _ = self.send(f"{name}: code", self.user, url, fields)
        query = urllib.parse.parse_qs(urllib.parse.urlsplit(kept["location"] or "").query)
        return query.get("code", [""])[0]

    def tokens(self, name: str, address: str = "", headers=None, **fields) -> dict:
        """Asks for tokens."""
        fields = {key: value for key, value in fields.items() if value is not None}
        url = f"{address or self.taker}/oauth/token"
        _, body = self.send(name, self.other, url, fields, **(headers or {}))
        try:
            return json.loads(body)
        except json.JSONDecodeError:
            return {}

    def ping(self, name: str, token: str) -> None:
        request = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode()
        self.send(name, self.other, f"{self.taker}/mcp", request, Authorization=f"Bearer {token}",
                  Content_Type="application/json")


def basic(client: str, secret: str) -> dict[str, str]:
    text = f"{urllib.parse.quote(client)}:{urllib.parse.quote(secret)}"
    return {"Authorization": "Basic " + base64.b64encode(text.encode()).decode()}


def public(steps: Steps) -> None:
    """A client without a secret."""
    def ask(**changes):
        return {"grant_type": "authorization_code", "client_id": "pub_client", "redirect_uri": ADDRESS,
                "code_verifier": VERIFIER, **changes}

    code = steps.code("public", "pub_client", state="a b&c", scope="read write")
    found = steps.tokens("public: tokens", **ask(code=code))
    steps.ping("public: use the token", found.get("access_token", ""))
    steps.tokens("public: the code again", **ask(code=code))
    steps.ping("public: the token after that", found.get("access_token", ""))
    for name, changes in {
        "wrong verifier": {"code_verifier": "x" * 43}, "short verifier": {"code_verifier": "x"},
        "no verifier": {"code_verifier": None}, "other address": {"redirect_uri": "https://evil.example.com"},
        "no address": {"redirect_uri": None}, "no client": {"client_id": None},
        "unknown client": {"client_id": "nope"}, "other client": {"client_id": "scoped_client"},
        "a secret": {"client_secret": "x"}, "empty secret": {"client_secret": ""}, "no grant": {"grant_type": None},
        "unknown grant": {"grant_type": "password"}, "no code": {"code": None}, "wrong code": {"code": "nope"},
        "stored name of the code": {"code": "code1"}, "a changed code": {"code": "change"},
    }.items():
        code = steps.code(f"public, {name}", "pub_client")
        if changes.get("code") == "change":
            changes = {"code": code[:-1] + ("0" if code[-1] != "0" else "1")}
        steps.tokens(f"public, {name}: tokens", **ask(**{"code": code, **changes}))


def refresh(steps: Steps) -> None:
    """New tokens for a refresh token."""
    def first(name: str) -> dict:
        return steps.tokens(f"{name}: tokens", steps.maker, grant_type="authorization_code", client_id="pub_client",
                            redirect_uri=ADDRESS, code_verifier=VERIFIER,
                            code=steps.code(name, "pub_client", scope="read write"))

    def ask(name: str, token, **changes) -> dict:
        return steps.tokens(name, **{"grant_type": "refresh_token", "client_id": "pub_client",
                                     "refresh_token": token, **changes})

    old = first("refresh")
    new = ask("refresh: new tokens", old.get("refresh_token"))
    steps.ping("refresh: the new token", new.get("access_token", ""))
    steps.ping("refresh: the old token", old.get("access_token", ""))
    ask("refresh: the old one again", old.get("refresh_token"))
    steps.ping("refresh: the new token after that", new.get("access_token", ""))
    ask("refresh: the new one", new.get("refresh_token"))
    for name, changes in {"fewer scopes": {"scope": "read"}, "more scopes": {"scope": "read admin"},
                          "other client": {"client_id": "scoped_client"}, "no client": {"client_id": None},
                          "wrong token": {"refresh_token": "nope"}, "no token": {"refresh_token": None}}.items():
        ask(f"refresh, {name}", first(f"refresh, {name}").get("refresh_token"), **changes)


def confidential(steps: Steps) -> None:
    """A client with a secret."""
    for name, headers, changes in [
        ("in the body", {}, {"client_id": "secret_client", "client_secret": SECRET}),
        ("in the header", basic("secret_client", SECRET), {}),
        ("in both", basic("secret_client", SECRET), {"client_id": "secret_client", "client_secret": SECRET}),
        ("wrong", {}, {"client_id": "secret_client", "client_secret": "x"}),
        ("wrong in the header", basic("secret_client", "x"), {}),
        ("no secret", {}, {"client_id": "secret_client"}),
        ("broken header", {"Authorization": "Basic %%%"}, {}),
        ("other header", {"Authorization": "Bearer x"}, {"client_id": "secret_client"}),
    ]:
        code = steps.code(f"secret, {name}", "secret_client")
        steps.tokens(f"secret, {name}: tokens", headers=headers, grant_type="authorization_code", code=code,
                     redirect_uri=ADDRESS, code_verifier=VERIFIER, **changes)


def administration(steps: Steps) -> None:
    """The pages show a new secret one time, and it is valid."""
    def act(name: str, path: str, /, **fields) -> str:
        page = steps.user.open(f"{steps.maker}/admin/oauth").read().decode()
        token = TOKEN.search(page, page.index(f'action="{path}"'))[1]
        steps.send(name, steps.user, steps.maker + path, {"_token": token, **fields})
        page = steps.user.open(f"{steps.maker}/admin/oauth").read().decode()
        secret = re.search(r"client_secret:</strong> <code>([^<]+)", page)
        again = steps.user.open(f"{steps.maker}/admin/oauth").read().decode()
        steps.answers.append((f"{name}: shown", f"{bool(secret)} {'client_secret:</strong>' in again}"))
        return secret[1] if secret else ""

    def use(name: str, client: str, secret: str) -> None:
        steps.tokens(name, grant_type="authorization_code", client_id=client, client_secret=secret,
                     redirect_uri=ADDRESS, code_verifier=VERIFIER, code=steps.code(name, client))

    fields = {"name": "Made", "redirect_uris": ADDRESS, "is_confidential": "1"}
    secret = act("create", "/admin/oauth/clients/create", client_id="made", **fields)
    use("create: use the secret", "made", secret)
    act("create without an id", "/admin/oauth/clients/create", **fields)
    new = act("rotate", "/admin/oauth/clients/2/rotate-secret")
    use("rotate: the old secret", "secret_client", SECRET)
    use("rotate: the new secret", "secret_client", new)
    secret = act("becomes confidential", "/admin/oauth/clients/1/update", **fields)
    use("becomes confidential: use the secret", "pub_client", secret)


PARTS = [public, refresh, confidential, administration]


def compare(part) -> list[bool]:
    """All four ways of one part."""
    runs = []
    for maker in SERVERS.values():
        for taker in SERVERS.values():
            start = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
            steps = Steps(maker, taker)
            try:
                part(steps)
                rows = from_start(without_random(sql(ROWS)), start)
            finally:
                restore()
            runs.append((steps.answers, rows))
    names = [f"{maker} to {taker}" for maker in SERVERS for taker in SERVERS]
    results = []
    for index, (step, answer) in enumerate(runs[0][0]):
        others = [run[0][index] for run in runs]
        results.append(all(other == (step, answer) for other in others))
        print("same     " if results[-1] else "DIFFERENT", f"{part.__name__}, {step}", answer[:5])
        if not results[-1] or os.environ.get("SHOW"):
            print(*(f"  {name}: {other[1]}" for name, other in zip(names, others)), sep="\n")
    for name, (_, rows) in zip(names, runs):
        results.append(rows == runs[0][1])
        print("same     " if results[-1] else "DIFFERENT", f"{part.__name__}, database after {name}")
        if not results[-1]:
            lines = [set(text.splitlines()) for text in (runs[0][1], rows)]
            print(*(f"  first: {line}" for line in sorted(lines[0] - lines[1])), sep="\n")
            print(*(f"  this:  {line}" for line in sorted(lines[1] - lines[0])), sep="\n")
    return results


def main() -> int:
    reset = RESET.read_text(encoding="utf-8")
    change(reset + (HERE / "forms.sql").read_text(encoding="utf-8"))
    snapshot()
    restore()
    results = []
    try:
        for part in PARTS:
            if not sys.argv[1:] or part.__name__ in sys.argv[1:]:
                results += compare(part)
    finally:
        restore()
        forget()
        change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
