#!/usr/bin/env python3
"""Compares the API for clients with a JSON Web Token.

    JWT_KEY=private.pem COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/api-jwt/compare/tokens.py

The variables are those of `compare/two_factor.py`. `JWT_KEY` is a file with a
private RSA key; `openssl genrsa 2048` makes one. Both servers have its public
key in `KIMAI_APIJWT_PUBLIC_KEY`. Kimai also needs the lines in `security.yaml`
that the plugin asks for. The script needs `openssl`.

For a token that is not valid, Kimai gives an error page and the port gives the
status 403. The script only shows these answers. In the first answer for a new
user, Kimai has only three preferences, because it did not load the others.
"""

import base64
import json
import os
import pathlib
import subprocess
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change, sql  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

ME = "/api/users/me"


def encode(content):
    return base64.urlsafe_b64encode(content).decode().rstrip("=")


def token(claims, algorithm="RS256"):
    header = {"typ": "JWT", "alg": algorithm}
    text = ".".join(encode(json.dumps(part).encode()) for part in (header, claims))
    command = ["openssl", "dgst", "-sha256", "-sign", os.environ["JWT_KEY"]]
    signature = subprocess.run(command, input=text.encode(), capture_output=True, check=True).stdout
    return f"{text}.{encode(signature)}"


def claims(name, **more):
    now = int(time.time())
    values = {"email": f"{name}@example.test", "given_name": "Ünïcode", "family_name": "Name",
            "preferred_username": name, "iat": now, "nbf": now, "exp": now + 600, **more}
    return {name: value for name, value in values.items() if value is not None}


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8"))
    comparison = TwoFactorComparison()
    flow = Flow(comparison, "token", accounts)

    def get(name, text, path=ME, accept="application/json"):
        return flow.get(path, name, {"Authorization": f"Bearer {text}", "Accept": accept})

    get("new user", token(claims("fresh")))
    print(sql("SELECT username, email, alias, enabled, auth, roles FROM kimai2_users WHERE username = 'fresh';"))
    get("the same user", token(claims("fresh", given_name="Other")))
    print(sql("SELECT username, email, alias, enabled, auth, roles FROM kimai2_users WHERE username = 'fresh';"))
    get("known user", token(claims("worker")))
    get("list", token(claims("worker")), "/api/timesheets?size=3")
    get("no permission", token(claims("worker")), "/api/users")
    get("empty names", token(claims("plain", given_name="", family_name="")))
    change("UPDATE kimai2_users SET enabled = 0 WHERE username = 'plain';")
    get("user who is not enabled", token(claims("plain")))
    flow.get(ME, "no token", {"Accept": "application/json"})

    good = token(claims("worker"))
    now = int(time.time())
    for name, text in [
        ("old", token(claims("worker", exp=now - 1))),
        ("not yet", token(claims("worker", nbf=now + 100))),
        ("from the future", token(claims("worker", iat=now + 100, nbf=None))),
        ("other signature", good[:-8] + "AAAAAAAA"),
        ("other claims", ".".join([good.split(".")[0], encode(json.dumps(claims("boss")).encode()), good.split(".")[2]])),
        ("no algorithm", token(claims("worker"), "none")),
        ("no claims", token({})),
    ]:
        headers = {"Authorization": f"Bearer {text}", "Accept": "application/json"}
        answers = [client.request("GET", ME, headers=headers) for client in flow.clients]
        print(f"{name}: Kimai {answers[0][0]}, port {answers[1][0]} {answers[1][2]}")
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
