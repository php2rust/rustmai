#!/usr/bin/env python3
"""Compares the sign-in with LDAP. Usage: python3 compare/ldap.py [FILE ...]

It needs the users `worker` and `boss` (see README.md), the variables of
`external.py`, and an OpenLDAP server with the entries of `ldap/directory.ldif`,
whose address for both servers is in `LDAP_HOST`. For each settings file in
`ldap/`, the script signs in on both servers and compares the answers and the
accounts in the database.
"""

import os
import sys
from pathlib import Path

from external import ROWS, Accounts, servers, settings_file, shell, sql
from forms import Fields
from scenarios import plain
from sign_in import VERSION_DIFFERENCES, Comparison, forms, new_clients

FILES = Path(__file__).resolve().parent / "ldap"
PASSWORD = os.environ.get("COMPARE_PASSWORD", "password123")
LDAP_USER = "UPDATE kimai2_users SET auth = 'ldap', password = '' WHERE username = 'worker';"
SAML_USER = "UPDATE kimai2_users SET auth = 'saml' WHERE username = 'worker';"
DISABLED = "UPDATE kimai2_users SET enabled = 0 WHERE username = 'worker';"

# The hash of "password123" that an older version of PHP makes.
OLD_HASH = "UPDATE kimai2_users SET password = '$2y$10$myouo7qVJuHfS3nOeThjvel7zIpvO8RXTbuM6yMVDKVMYSAMllOiC' WHERE username = 'boss';"

# The name, the password and a change of the database.
SIGN_INS = {
    "new user": ("anna", "secret-anna", ""),
    "new user, name in capitals": ("ANNA", "secret-anna", ""),
    "new user, wrong password": ("anna", "wrong", ""),
    "new user, no password": ("anna", "", ""),
    "new user, name with a star": ("ann*", "secret-anna", ""),
    "new user, DN": ("uid=anna,ou=people,dc=example,dc=org", "secret-anna", ""),
    "new user, domain": ("anna@example.org", "secret-anna", ""),
    "new user, short domain": ("EXAMPLE\\anna", "secret-anna", ""),
    "new user, other domain": ("anna@example.com", "secret-anna", ""),
    "wrong values": ("bernd", "secret-bernd", ""),
    "no mail address": ("carla", "secret-carla", ""),
    "mail address of another user": ("double", "secret-double", ""),
    "two persons": ("twin", "secret-twin", ""),
    "refused by the filter": ("robot", "secret-robot", ""),
    "unknown": ("nobody", "secret", ""),
    "stored user, LDAP password": ("worker", "secret-worker", ""),
    "stored user, own password": ("worker", PASSWORD, ""),
    "stored user, wrong password": ("worker", "wrong", ""),
    "stored user, mail address": ("worker@example.com", "secret-worker", ""),
    "stored user of LDAP": ("worker", "secret-worker", LDAP_USER),
    "stored user of LDAP, wrong password": ("worker", PASSWORD, LDAP_USER),
    "stored user of SAML": ("worker", PASSWORD, SAML_USER),
    "stored user of SAML, LDAP password": ("worker", "secret-worker", SAML_USER),
    "disabled": ("worker", "secret-worker", DISABLED),
    "only in the database": ("boss", PASSWORD, ""),
    "only in the database, wrong password": ("boss", "wrong", ""),
    "only in the database, old hash": ("boss", "password123", OLD_HASH),
}


def compare(comparison, accounts, setting):
    for number, (case, (user, password, changes)) in enumerate(SIGN_INS.items(), 2):
        name = f"{setting} - {case}"
        answers, rows = [], []
        clients = new_clients()
        # Both servers forget the failures of the case before.
        shell("KIMAI_SHELL", "rm -rf /opt/kimai/var/cache/prod/pools")
        clients[1].source = (f"127.0.0.{number}", 0)
        for client in clients:
            accounts.reset(changes)
            page = client.request("GET", "/en/login")
            form = forms([client], [page], user, password)[0]
            answers.append([client.request("POST", "/en/login_check", form)])
            for path in ["/en/login", "/en/profile/" + user.split("@")[0]]:
                answers[-1].append(client.request("GET", path))
            client.cookies.pop("KIMAI_SESSION", None)
            answers[-1].append(client.request("GET", "/en/homepage"))
            rows.append((200, [], sql(ROWS)))
        for step, pair in zip(["sign-in", "next page", "profile", "remembered"], zip(*answers)):
            comparison.check(f"{name}, {step}", clients, pair)
        comparison.check(f"{name}, database", clients, rows)
        if os.environ.get("SHOW"):
            print(name, answers[0][0][0], dict(answers[0][0][1]).get("Location"))


def compare_account(comparison, accounts, setting):
    """An administrator gives an account of LDAP a password of the program."""
    path = "/en/profile/worker/edit"
    for auth in ["ldap", "kimai", "other"]:
        clients, answers, rows = new_clients(), [], []
        for client in clients:
            accounts.reset(LDAP_USER)
            page = client.request("GET", "/en/login")
            client.request("POST", "/en/login_check", forms([client], [page], "boss", PASSWORD)[0])
            page = client.request("GET", path)
            fields = Fields("user_edit")
            fields.feed(page[2])
            sent = [pair for pair in fields.fields if pair[0] != "user_edit[auth]"]
            answers.append([page, client.request("POST", path, [*sent, ("user_edit[auth]", auth)])])
            rows.append((200, [], sql(ROWS)))
        name = f"{setting} - authentication {auth}"
        for step, pair in zip(["form", "answer"], zip(*answers)):
            comparison.check(f"{name}, {step}", clients, [mask_form(answer) for answer in pair])
        comparison.check(f"{name}, database", clients, rows)


def mask_form(answer):
    status, headers, content = answer
    return status, headers, "\n".join(plain(content))


def main():
    comparison = Comparison()
    VERSION_DIFFERENCES.update({
        f"refused - new user, no password, {step}": "Symfony 8 refuses an empty password before it asks for the user"
        for step in ["sign-in", "next page"]
    })
    wanted = [name for name in sys.argv[1:] if not name.startswith("-")] or sorted(path.stem for path in FILES.glob("*.yaml"))
    with Accounts() as accounts:
        for setting in wanted:
            text = settings_file(FILES / f"{setting}.yaml", {"LDAP_HOST": os.environ["LDAP_HOST"]})
            with servers(text):
                compare(comparison, accounts, setting)
                compare_account(comparison, accounts, setting)
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
