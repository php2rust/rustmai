#!/usr/bin/env python3
"""Compares the actions of the page: to mark records as billed, to open them
again, and to take the last action back.

    COMPARE_USERS=... DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 plugins/abrechnung/compare/billing.py [NAME ...]

The script needs both servers with the plugin. Use only a test database.
"""

import json
import os
import pathlib
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

FOLDER = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(FOLDER.parents[2] / "compare"))

from scenarios import FILES, SERVERS, Browser, change, is_same, sign_in, sql  # noqa: E402

RESET = (FILES / "reset.sql").read_text(encoding="utf-8")
SETTINGS = RESET + (FOLDER / "billing.sql").read_text(encoding="utf-8")
ROWS = ("SELECT id, exported, start_time, end_time, duration, rate, internal_rate, hourly_rate, fixed_rate, billable,"
        " modified_at > NOW() - INTERVAL 1 MINUTE AS now FROM kimai2_timesheet WHERE id BETWEEN 101 AND 130 ORDER BY id;")
PAGE = "/en/abrechnung"
MARK = PAGE + "/mark"
XHR = {"X-Requested-With": "XMLHttpRequest"}
JSON = {"Accept": "application/json"}
# The answer to the last action has the address and the ids.
UNDO = "undo"
NO_RIGHT = "DELETE FROM kimai2_roles_permissions WHERE permission = '%s';"
REFUSE = ("INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, '%s', 0 FROM kimai2_roles"
          " WHERE name = '%s';")

# The name, the user, the SQL before, and the steps: the address, the fields and
# the headers. A text in place of a step is SQL.
CASES = [
    ("mark", "boss", "", [(MARK, {"action": "mark", "ids[]": [101, 102, 103, 104]}, XHR), (UNDO, {}, XHR), (UNDO, {}, XHR)]),
    ("mark in German", "boss", "", [("/de/abrechnung/mark", {"action": "mark", "ids[]": [101, 104, 117, 9999]}, XHR), (UNDO, {}, XHR)]),
    ("mark without a script", "boss", "", [(MARK, {"action": "mark", "ids[]": [101, 102]}, {}), (MARK, {"action": "unmark", "ids[]": [101, 104]}, {})]),
    ("mark with the filter", "boss", "", [
        (MARK + "?action=mark&period=2026-04&customers[]=1&customers[]=x&state=all&orderBy=rate&order=DESC&searchTerm=a+b&users=3&page=2",
         {"timesheets[]": [101, 102]}, {})]),
    ("mark with a wrong filter", "boss", "", [
        (MARK + "?action=mark&period[]=2026&customers[][]=1&state=open&orderBy=begin&order=ASC&searchTerm[]=x&users[]=-1", {"ids[]": [101]}, {})]),
    ("JSON", "boss", "", [(MARK, {"action": "mark", "ids[]": [101]}, JSON), (UNDO, {}, {"Accept": "text/html, application/json;q=0.5"})]),
    ("other type", "boss", "", [(MARK, {"action": "mark", "ids[]": [101]}, {"Accept": "application/*"})]),
    ("two times", "boss", "", [(MARK, {"action": "mark", "ids[]": [101, 102]}, XHR), (MARK, {"action": "mark", "ids[]": [102, 103, 103]}, XHR)]),
    ("nothing new", "boss", "", [(MARK, {"action": "mark", "ids[]": [104, 108]}, XHR), (MARK, {"action": "unmark", "ids[]": [101]}, {})]),
    ("without an amount", "boss", "", [(MARK, {"action": "mark", "ids[]": [106, 117, 130, 121]}, XHR)]),
    ("one without an amount", "boss", "", [(MARK, {"action": "mark", "ids[]": [117]}, XHR)]),
    ("not billable and open", "boss", "", [(MARK, {"action": "mark", "ids[]": [110, 121, 190]}, XHR)]),
    ("open again", "boss", "", [(MARK, {"action": "unmark", "ids[]": [104, 108, 101]}, XHR), (UNDO, {}, XHR)]),
    ("open again without the right", "worker", "", [
        (MARK, {"action": "unmark", "ids[]": [*range(101, 131)]}, XHR), (MARK, {"action": "unmark", "ids[]": [104]}, XHR)]),
    ("only own records", "worker", "", [(MARK, {"action": "mark", "ids[]": [*range(101, 131)]}, XHR), (UNDO, {}, XHR)]),
    ("only records of others", "lead", "", [(MARK, {"action": "mark", "ids[]": [*range(101, 131)]}, XHR), (UNDO, {}, {})]),
    ("no permission for the page", "worker", NO_RIGHT % "view_invoice", [(MARK, {"action": "mark", "ids[]": [101]}, XHR)]),
    ("no permission for the state", "worker", NO_RIGHT % "edit_export_own_timesheet", [(MARK, {"action": "mark", "ids[]": [*range(101, 105)]}, XHR)]),
    ("lost the permission", "worker", "", [
        (MARK, {"action": "mark", "ids[]": [*range(101, 111)]}, XHR), NO_RIGHT % "edit_export_own_timesheet", (UNDO, {}, XHR)]),
    ("other amounts", "boss", "INSERT INTO kimai2_customers_rates (customer_id, rate, fixed) VALUES (1, 99, 0), (2, 5, 1);"
     "INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rounding.default.begin', '60'),"
     " ('timesheet.rounding.default.end', '60'), ('timesheet.rounding.default.duration', '60');",
     [(MARK, {"action": "mark", "ids[]": [*range(101, 111)]}, XHR), (UNDO, {}, XHR)]),
    ("no rate", "boss", "UPDATE kimai2_timesheet SET rate = 12.5, internal_rate = NULL, hourly_rate = NULL, fixed_rate = NULL;",
     [(MARK, {"action": "mark", "ids[]": [*range(101, 106)]}, XHR), (UNDO, {}, XHR)]),
    ("changed after it", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101, 102, 103]}, XHR),
        "UPDATE kimai2_timesheet SET modified_at = '2026-01-01 00:00:00' WHERE id = 102;", (UNDO, {}, XHR)]),
    ("all changed after it", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101]}, XHR), "UPDATE kimai2_timesheet SET exported = 0 WHERE id = 101;", (UNDO, {}, XHR)]),
    ("deleted after it", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101, 102]}, XHR), "DELETE FROM kimai2_timesheet WHERE id = 101;", (UNDO, {}, XHR)]),
    ("a part", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101, 102, 103]}, XHR), (UNDO, {"ids[]": [101, 103, 101]}, XHR), (UNDO, {"ids[]": [102]}, XHR)]),
    ("other records", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101, 102]}, XHR), (UNDO, {"ids[]": [101, 105]}, XHR), (UNDO, {"ids[]": [0]}, {}),
        (UNDO, {"ids[]": ["x"]}, XHR), (UNDO, {}, XHR)]),
    ("undo of the undo", "boss", "", [(MARK, {"action": "mark", "ids[]": [101]}, XHR), (PAGE + "/undo/" + "0" * 32, {}, XHR), (PAGE + "/undo/" + "0" * 32, {}, {})]),
    ("undo with a wrong name", "boss", "", [(PAGE + "/undo/" + "x" * 32, {}, XHR), (PAGE + "/undo/" + "A" * 32, {}, XHR)]),
    ("wrong token", "boss", "", [
        (MARK, {"action": "mark", "ids[]": [101], "_token": "wrong"}, XHR), (MARK + "?state=all", {"action": "mark", "ids[]": [101], "_token": "wrong"}, {}),
        (MARK, {"action": "mark", "ids[]": [101], "_token": ""}, JSON), (PAGE + "/undo/" + "0" * 32, {"_token": "wrong"}, XHR),
        (PAGE + "/undo/" + "0" * 32, {"_token": "wrong"}, {}), (MARK, {"_token[]": ["x"]}, XHR)]),
    ("wrong action", "boss", "", [
        (MARK, {"action": "toggle", "ids[]": [101]}, XHR), (MARK, {"ids[]": [101]}, XHR), (MARK, {"action": "", "ids[]": [101]}, {}),
        (MARK + "?action=mark", {"action": "nope", "ids[]": [101]}, XHR), (MARK, {"action[]": ["mark"], "ids[]": [101]}, XHR),
        (MARK + "?action[]=mark", {"action": "mark", "ids[]": [101]}, XHR)]),
    ("no records", "boss", "", [
        (MARK, {"action": "mark"}, XHR), (MARK, {"action": "mark"}, {}), (MARK, {"action": "mark", "ids[]": ["x", 0, -5]}, XHR),
        (MARK, {"action": "mark", "ids": "101"}, XHR), (MARK, {"action": "mark", "ids[][]": ["101"]}, XHR),
        (MARK, {"action": "mark", "ids[]": ["101abc", "1.02e2", " 103"]}, XHR)]),
    ("only reads", "boss", "", [(MARK, None, XHR), (PAGE + "/undo/" + "0" * 32, None, {})]),
]


def send(browser: Browser, path: str, fields: dict | None, headers: dict) -> tuple[int, str, str]:
    """Sends a form, or only opens the page."""
    data = None if fields is None else urllib.parse.urlencode(fields, doseq=True).encode()
    request = urllib.request.Request(browser.address + path, data, headers)
    try:
        answer = browser.opener.open(request)
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    return answer.status, target, answer.read().decode(errors="replace")


def run(browser: Browser, steps: list) -> tuple[int, str, str]:
    """All steps of a case, with the rows and the next page after each."""
    token = re.search(r'data-kpu-token="([^"]+)"', browser.get(PAGE)[2])
    token = token[1] if token else "none"
    shown, undo = [], None
    for step in steps:
        if isinstance(step, str):
            sql(step)
            continue
        path, fields, headers = step
        if path == UNDO:
            path = undo or PAGE + "/undo/" + "f" * 32
        if fields is not None and not any(name.startswith("_token") for name in fields):
            fields = {"_token": token, **fields}
        status, target, page = send(browser, path, fields, headers)
        if page.startswith("{"):
            data = json.loads(page)
            if data.get("undo"):
                undo = data["undo"]["url"]
                page = page.replace(json.dumps(data["undo"]["token"])[1:-1], "TOKEN")
            # The name of the action is random.
            page = re.sub(r"[0-9a-f]{32}", "NAME", page)
        elif status >= 400:
            page = re.sub(r"(?s)<(style|script).*?</\1>", "", page)
        shown += [f"{status} {target}", page, sql(ROWS)]
        if status == 302 and "/login" not in target:
            shown.append(re.sub(r'(token=|value=)"[^"]{40,}"', "", browser.get(target)[2]))
    return status, target, "\n".join(shown)


def main() -> int:
    passwords = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    wanted = sys.argv[1:]
    results = []
    try:
        for name, user, before, steps in CASES:
            if wanted and not any(name.startswith(text) for text in wanted):
                continue
            answers = []
            for address in SERVERS.values():
                change(SETTINGS + before)
                browser = Browser(address, "")
                browser.opener = sign_in(address, user, passwords[user])
                answers.append(run(browser, steps))
            results.append(is_same(name, answers))
            time.sleep(0.1)
    finally:
        change(RESET)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
