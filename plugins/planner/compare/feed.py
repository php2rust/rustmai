#!/usr/bin/env python3
"""Compares the calendar feed of the planner, which a calendar program reads without a sign-in.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/planner/compare/feed.py

See `compare/scenarios.py` for the variables. The script reads the feeds of
`pages.sql` with different settings. Then it makes new addresses in the
pages and reads them too. The name of the program, the host and the time of
the answer are different on purpose, so it removes them. Use only a test database.
"""

import difflib
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

from scenarios import SERVERS, NoRedirect, change, sign_in, sql  # noqa: E402

WORKER = "00112233445566778899aabbccddeeff" * 2
LEAD = "ffeeddccbbaa99887766554433221100" * 2
TABLES = ["kimai2_planner_calendar_tokens", "kimai2_planned_activities", "kimai2_planner_reservations"]
HEADERS = ["content-type", "content-disposition", "cache-control", "x-robots-tag", "referrer-policy"]
DIFFERENT = [
    (re.compile(r"PRODID:.*"), "PRODID"),
    (re.compile(r"DTSTAMP:\d{8}T\d{6}Z"), "DTSTAMP"),
    (re.compile(r"(127\.0\.0\.1|localhost):\d+"), "HOST"),
]
ADDRESS = re.compile(r"planner-calendar/([0-9a-f]{64})\.ics")
TOKEN = re.compile(r'action="/en/planner/calendar".*?name="_token" value="([^"]+)"', re.DOTALL)
CONFIGURATION = "INSERT INTO kimai2_configuration (name, value) VALUES ('{}', '{}') ON DUPLICATE KEY UPDATE value = VALUES(value);"
# Removes the rows of `pages.sql`.
FORGET = (
    "".join(f"DELETE FROM {table};" for table in TABLES)
    + "DELETE FROM kimai2_projects WHERE id IN (981, 982, 983); DELETE FROM kimai2_customers WHERE id IN (981, 982);"
    "DELETE FROM kimai2_teams WHERE id IN (981, 982); DELETE FROM kimai2_configuration WHERE name LIKE 'planner.%';"
)
# The settings of each case, and the addresses that it reads.
SETTINGS = {
    "default": "",
    "with comments": CONFIGURATION.format("planner.calendar_comments", "1"),
    "without the choice of users": CONFIGURATION.format("planner.calendar_comments_user", "0"),
    "user without an account": "UPDATE kimai2_users SET enabled = 0 WHERE id = 2;",
    "user without the permission": "INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'); INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)"
    " SELECT id, 'calendar_feed_planner', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';",
    "user in Tokyo": "INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timezone', 'Asia/Tokyo')"
    " ON DUPLICATE KEY UPDATE value = VALUES(value);",
    "user with German": "INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'language', 'de'), (2, 'locale', 'de')"
    " ON DUPLICATE KEY UPDATE value = VALUES(value);",
}


def read(opener, address: str, token: str, method: str = "GET") -> list[str]:
    """The status, the headers and the lines of a feed."""
    request = urllib.request.Request(f"{address}/planner-calendar/{token}.ics", method=method)
    try:
        answer = opener.open(request)
    except urllib.error.HTTPError as error:
        return [str(error.code)]
    text = answer.read().decode()
    for pattern, name in DIFFERENT:
        text = pattern.sub(name, text)
    return [str(answer.status), *(f"{name}: {answer.headers[name]}" for name in HEADERS), *map(repr, text.splitlines(keepends=True))]


def renew(address: str, user: str, password: str) -> list[str]:
    """Makes a new address in the page of the user, and reads the old and the new one."""
    browser = sign_in(address, user, password)
    page = f"{address}/en/planner/calendar"
    token = TOKEN.search(browser.open(page).read().decode())
    fields = urllib.parse.urlencode({"_token": token[1], "action": "reset", "include_comments": "1"}).encode()
    try:
        browser.open(page, fields)
    except urllib.error.HTTPError as error:
        print("  ", user, error.code, error.headers["Location"])
    found = ADDRESS.search(browser.open(page).read().decode())
    again = ADDRESS.search(browser.open(page).read().decode())
    stored = sql("SELECT user_id, LENGTH(token), hashed, include_comments FROM kimai2_planner_calendar_tokens ORDER BY user_id;")
    lines = [f"shown {found is not None}, shown again {again is not None}", *stored.splitlines()]
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect)
    return lines + (read(opener, address, found[1]) if found else []) + read(opener, address, WORKER)


def compare(name: str, results: list[list[str]], least: int) -> bool:
    """Prints the result of one case."""
    same = results[0] == results[1] and len(results[0]) >= least
    print("same     " if same else "DIFFERENT", name, results[0][0], len(results[0]), "lines")
    if not same:
        print(*list(difflib.unified_diff(*results, "Kimai", "port", lineterm="", n=0))[:40], sep="\n")
    return same


def main() -> int:
    data = (HERE / "pages.sql").read_text()
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    changed = [*TABLES, "kimai2_configuration", "kimai2_roles", "kimai2_roles_permissions", "kimai2_user_preferences", "kimai2_users_teams", "kimai2_projects_teams"]
    # The rows that an earlier comparison did not remove.
    sql(FORGET)
    for table in changed:
        sql(f"DROP TABLE IF EXISTS compare_{table}; CREATE TABLE compare_{table} SELECT * FROM {table};")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect)
    results = []
    known = f"UPDATE kimai2_planner_calendar_tokens SET token = SHA2('{LEAD}', 256) WHERE user_id = 3;"

    def reset() -> None:
        tables = "".join(f"DELETE FROM {table}; INSERT INTO {table} SELECT * FROM compare_{table};" for table in reversed(changed))
        change(f"{FORGET} SET FOREIGN_KEY_CHECKS = 0; UPDATE kimai2_users SET enabled = 1 WHERE id = 2; {tables}")

    try:
        for setting, text in SETTINGS.items():
            reset()
            change(data + known + text)
            for user, token in [("worker", WORKER), ("lead", LEAD), ("nobody", "0" * 64), ("a wrong address", "0" * 63)]:
                answers = [read(opener, address, token) for address in SERVERS.values()]
                is_open = user == "lead" or (user == "worker" and not setting.startswith("user without"))
                results.append(compare(f"{setting}: {user}", answers, 20 if is_open else 1))
        for setting, text in {"default": "", "hashed": CONFIGURATION.format("planner.calendar_hash_tokens", "1")}.items():
            for user in ("worker", "boss"):
                answers = []
                for address in SERVERS.values():
                    reset()
                    change(data + text)
                    answers.append(renew(address, user, accounts[user]))
                results.append(compare(f"new address, {setting}: {user}", answers, 10))
    finally:
        reset()
        sql("".join(f"DROP TABLE IF EXISTS compare_{table};" for table in changed))
    print(sum(results), "of", len(results), "feeds are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
