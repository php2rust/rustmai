#!/usr/bin/env python3
"""Compares the teams and users after a sign-in with SAML and after the command.

    DATABASE_SHELL='mariadb ... kimai' KIMAI_SHELL='docker exec -i kimai sh' \\
        REFERENCE_COMMAND='docker exec -u www-data kimai php /opt/kimai/bin/console' \\
        PROGRAM=rustmai-with-plugins RUSTMAI_PLUGINS=aak-saml \\
        python3 plugins/aak-saml/compare/sign_ins.py

The other variables are those of `compare/saml.py`, which is the identity
provider here too. Each case is a list of sign-ins. The script compares the
answers, the next page and the rows after each of them. Then the command
reads the log of the same sign-ins again.
"""

import os
import pathlib
import re
import shlex
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve()
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "compare"))

import saml  # noqa: E402
from external import servers, settings_file, sql  # noqa: E402
from sign_in import Comparison, new_clients  # noqa: E402

TABLES = [
    "kimai2_users", "kimai2_user_preferences", "kimai2_teams", "kimai2_users_teams", "kimai2_aak_saml_team_meta",
    "kimai2_aak_saml_claims_log",
]
ROWS = """
SELECT u.username, u.email, u.alias, u.title, u.account, u.enabled, u.roles, u.auth, u.password = '', s.username
FROM kimai2_users u LEFT JOIN kimai2_users s ON s.id = u.supervisor_id ORDER BY u.id;
SELECT u.username, p.name, p.value FROM kimai2_user_preferences p JOIN kimai2_users u ON u.id = p.user_id
WHERE u.id > 3 ORDER BY u.id, p.name;
SELECT t.id, t.name, u.username, m.teamlead FROM kimai2_teams t LEFT JOIN kimai2_users_teams m ON m.team_id = t.id
LEFT JOIN kimai2_users u ON u.id = m.user_id ORDER BY t.id, u.username;
SELECT * FROM kimai2_aak_saml_team_meta ORDER BY id;
SELECT id, saml_user_email, login_success, claims_hash, claims, exceptionMessage, last_saml_login_at > logged_at,
ABS(TIMESTAMPDIFF(SECOND, last_saml_login_at, UTC_TIMESTAMP())) < 60 FROM kimai2_aak_saml_claims_log ORDER BY id;
"""
CLAIMS = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/"
EMAIL, NAME = f"{CLAIMS}emailaddress", f"{CLAIMS}name"
AZ = "http://schemas.microsoft.com/ws/2008/06/identity/claims/windowsaccountname"
NOBODY = {name: None for name in saml.ATTRIBUTES}
ANNA, BODIL, CARL = "anna@example.com", "bodil@example.com", "carl@example.com"


def person(email=ANNA, manager=BODIL, ids="1001;1004;1012;1103;6530", employees="", **more):
    """The claims of a user; `None` removes one."""
    names = {"az": AZ, "name": NAME, "leader": "personaleLederDisplayName", "team": "extensionAttribute12"}
    claims = {
        AZ: ["az1234"], NAME: [email.partition("@")[0].title()], EMAIL: [email], "companyname": ["Aarhus Kommune"],
        "division": ["Kultur og Borgerservice"], "department": ["Borgerservice og Biblioteker"], "extensionAttribute12": ["ITK"],
        "Office": ["ITK Development"], "extensionAttribute7": [ids], "personaleLederUPN": [manager],
        "personaleLederDisplayName": [manager.partition("@")[0].title()], "employeeList": [employees],
    }
    return claims | {names.get(name, name): value if value is None else [value] if isinstance(value, str) else value for name, value in more.items()}


LEAD = person(BODIL, CARL, employees=ANNA)
CASES = {
    "new user": [person()],
    "the same two times": [person(), person()],
    "other unit": [person(), person(ids="1001;1004;1012;1103;6531", Office="Other office")],
    "other manager": [person(), person(manager=CARL)],
    "other name of the unit": [person(), person(Office="New name")],
    "manager after the user": [person(), LEAD],
    "manager before the user": [LEAD, person(), LEAD],
    "manager with other employees": [person(), person(CARL), LEAD, person(CARL)],
    "manager with no employees after it": [LEAD, person(BODIL, CARL)],
    "manager of two units": [LEAD, person(BODIL, CARL, ids="1001;1004;1012;1103;7000", employees=ANNA)],
    "own manager": [person(ANNA, ANNA)],
    "own manager with employees": [person(ANNA, ANNA, employees=BODIL)],
    "known users": [person("worker@example.com", "lead@example.com"), person("lead@example.com", "boss@example.com", employees="worker")],
    "no manager": [person(manager="", ids="1001;1004", employees=ANNA)],
    "one id": [person(ids="1001")],
    "one id of a manager": [person(ids="1001", employees=BODIL)],
    "two ids": [person(ids="1001;1004")],
    "six ids": [person(ids="1;2;3;4;5;6")],
    "six ids of a manager": [person(ids="1;2;3;4;5;6", employees=f"{BODIL};;{CARL}")],
    "the same id again": [person(ids="5;5;5")],
    "ids with other characters": [person(ids="1x; 2;+3;4.9;5e1")],
    "id 0": [person(ids="1001;0")],
    "negative id": [person(ids="1001;-4")],
    "no ids": [person(ids="")],
    "id at the end is missing": [person(ids="1001;")],
    "large id": [person(ids="1001;99999999999")],
    "long names": [person(Office="Ø" * 120, name="Å" * 80, az="x" * 40, leader="Æ" * 90)],
    "long address of the manager": [person(manager="b" * 60 + "@example.com")],
    "wrong address of the manager": [person(manager="no address")],
    "short address of the manager": [person(manager="b")],
    "empty names": [person(name="", az="", Office="", leader="")],
    "markup": [person(Office="&lt;b&gt;A &amp; B&lt;/b&gt;", name="A &lt;i&gt;")],
    "missing claim": [person(), person(division=None)],
    "missing list of employees": [person(employeeList=None)],
    "two values": [person(department=["A", "B"])],
    "no value": [person(department=[])],
    "missing name": [person(name=None)],
    "wrong claims, then right ones": [person(ids="0"), person(), person(ids="0"), person()],
}


class Tables:
    """Brings the rows of the test database back to their first state."""

    def __enter__(self):
        for table in TABLES:
            sql(f"DROP TABLE IF EXISTS compare_{table}; CREATE TABLE compare_{table} AS SELECT * FROM {table};")
        return self

    def reset(self):
        changes = "".join(
            f"DELETE FROM {table}; INSERT INTO {table} SELECT * FROM compare_{table}; ALTER TABLE {table} AUTO_INCREMENT = 1;" for table in TABLES
        )
        sql(f"SET FOREIGN_KEY_CHECKS = 0; {changes}")

    def __exit__(self, *_):
        self.reset()
        for table in TABLES:
            sql(f"DROP TABLE compare_{table};")


def settings(names):
    """The example of the manual, with the claims of this plugin."""
    text = settings_file(saml.FILES / "plain.yaml", names)
    text = text.replace("$Email", f"${EMAIL}").replace("$FirstName $LastName", f"${NAME}")
    text = re.sub(r"\n +- \{ saml: \$\$Title.*", "", text)
    return text.replace("        title: Login", f"        usernameAttribute: '{EMAIL}'\n        title: Login")


def command(program, *arguments):
    done = subprocess.run([*program, "kimai:bundle:aak-saml:update-from-log", *arguments], capture_output=True, text=True, check=False)
    # The bar goes to the output for errors, where both also write their logs.
    lines = [line for line in (done.stdout + done.stderr).splitlines() if not re.match(r"\[?\d{4}-|\x1b", line)]
    # The drawing of the bar and the number of lines depend on the time.
    bars = [line for line in lines if re.match(r" +\d+ \[[-=>]+\] ", line)]
    counts = [line.split()[0] for line in (bars[:1] + bars[-1:])]
    return done.returncode, [], "\n".join([" to ".join(counts), *(line for line in lines if line not in bars)])


def check_command(comparison, tables, name, programs):
    """Both programs read the log of the sign-ins, but the users have no teams."""
    kept = ["kimai2_users", "kimai2_user_preferences", "kimai2_aak_saml_claims_log"]
    sql("".join(f"DROP TABLE IF EXISTS compare_new_{table}; CREATE TABLE compare_new_{table} AS SELECT * FROM {table};" for table in kept))
    changes = "".join(f"DELETE FROM {table}; INSERT INTO {table} SELECT * FROM compare_new_{table};" for table in kept)
    for arguments in [[], ["--user", ANNA], ["--user", "nobody@example.com"]]:
        answers, rows = [], []
        for program in programs:
            tables.reset()
            sql(f"SET FOREIGN_KEY_CHECKS = 0; {changes} UPDATE kimai2_users SET title = NULL, account = NULL, supervisor_id = NULL;")
            answers.append(command(program, *arguments))
            rows.append((200, [], sql(ROWS)))
        text = " ".join([name, "command", *arguments])
        comparison.check(text, new_clients(), answers)
        comparison.check(f"{text}, database", new_clients(), rows)
        if os.environ.get("SHOW"):
            print(text, *answers)
    sql("".join(f"DROP TABLE compare_new_{table};" for table in kept))


def sign_in(comparison, tables, keys, name, people):
    texts = {f"step {step}": {"xml": saml.response(user="x", attributes=NOBODY | claims), "steps": [saml.SIGN]} for step, claims in enumerate(people)}
    messages = saml.idp("messages", keys=keys, cases=texts)
    clients, results = new_clients(), []
    for client in clients:
        tables.reset()
        results.append([])
        for step in texts:
            client.cookies.clear()
            answer = saml.acs(client, messages[step])
            results[-1] += [answer, client.request("GET", "/en/homepage"), (200, [], sql(ROWS))]
        if os.environ.get("SHOW"):
            print(name, answer[0], saml.location(answer))
    for number, pair in enumerate(zip(*results)):
        step = ["sign-in", "next page", "database"][number % 3]
        comparison.check(f"{name}, {step} {number // 3 + 1}", clients, pair)


def main() -> int:
    comparison = Comparison()
    keys = saml.idp("keys", names=["idp", "sp", "other"])
    names = {"IDP_CERTIFICATE": saml.one_line(keys["idp"]["certificate"])}
    programs = [shlex.split(os.environ["REFERENCE_COMMAND"]), [str(ROOT / "target" / "debug" / os.environ["PROGRAM"])]]
    wanted = sys.argv[1:] or CASES
    with Tables() as tables, servers(settings(names)):
        for name in wanted:
            sign_in(comparison, tables, keys, name, CASES[name])
            check_command(comparison, tables, name, programs)
    for difference in comparison.failed:
        file = re.sub(r"[^A-Za-z0-9_.-]+", "_", difference) + ".diff"
        print(f"--- {difference}\n{(ROOT / 'compare' / 'out' / file).read_text()[:3000]}")
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
