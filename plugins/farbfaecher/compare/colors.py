#!/usr/bin/env python3
"""Compares the pages of the plugin and all that they change.

    COMPARE_USERS=... DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 plugins/farbfaecher/compare/colors.py [NAME ...]

The script needs both servers with the plugin. Use only a test database. The
list of old changes is in the data directory of each server: copy the files of
one server to the other one before the first run.
"""

import html
import json
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import uuid

FOLDER = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(FOLDER.parents[2] / "compare"))

from scenarios import FILES, SERVERS, Browser, change, is_same, sign_in, sql  # noqa: E402

RESET = (FILES / "reset.sql").read_text(encoding="utf-8")
START = RESET + (FOLDER / "colors.sql").read_text(encoding="utf-8")
ROWS = " UNION ALL ".join(
    f"SELECT '{table}', id, color, name FROM kimai2_{table}" for table in ("customers", "projects", "activities")
) + " ORDER BY 1, 2;"
PAGE = "/en/admin/farbfaecher"
PLAN = PAGE + "/plan?scope=%s&strategy=%s"
SUGGEST = PAGE + "/suggest?"
JSON = {"Accept": "application/json"}
UNKNOWN = "backup-20260101-000000-abcdef"
# The address of these steps comes from the last answer.
APPLY, UNDO, RESTORE, HISTORY = "apply", "undo", "restore", "history"
ALL = "all"


def setting(**values: object) -> str:
    rows = ", ".join(f"('farbfaecher.{name}', '{value}')" for name, value in values.items())
    return f"INSERT INTO kimai2_configuration (name, value) VALUES {rows};"


def scheme(*entries: tuple, start: str = "format: 1\ncolors:\n") -> str:
    lines = [f"    - {{ type: {kind}, path: {json.dumps(path, ensure_ascii=False)}, color: {json.dumps(color)} }}\n"
             for kind, path, color in entries]
    return start + "".join(lines)


GOOD = scheme(
    ("customer", ["Ada & Söhne"], "#ABCDEF"), ("customer", ["Delta"], "#123"), ("customer", ["Unknown"], "#123456"),
    ("customer", ["Eta"], "#111111"), ("customer", ["Epsilon"], "#d2d6de"), ("customer", ["beta GmbH"], "#3a88e4"),
    ("project", ["Ada & Söhne", "Project Z0"], "#777777"), ("activity", ["Activity 0"], "#222222"),
    ("activity", ["Activity 3"], "#333333"), ("activity", ["Activity 3"], "#444444"))
FILES_TO_SEND = {
    "good": GOOD,
    "with a mark and other line ends": "\ufeff" + GOOD.replace("\n", "\r\n"),
    "with a start": "---\n" + GOOD,
    "nothing to change": scheme(("customer", ["beta GmbH"], "#3a88e4")),
    "no colors": "format: 1\ncolors: []\n",
    "empty": "",
    "text": "text",
    "not YAML": "format: 1\ncolors: [",
    "no format": "colors: []\n",
    "another format": "format: 2\ncolors: []\n",
    "format as a text": "format: '1'\ncolors: []\n",
    "a map": "format: 1\ncolors: {a: 1}\n",
    "wrong type": scheme(("team", ["a"], "#123456")),
    "no type": "format: 1\ncolors:\n    - { path: [a], color: '#123456' }\n",
    "a text as an entry": "format: 1\ncolors:\n    - text\n",
    "wrong path": scheme(("customer", ["Ada & Söhne"], "#123456"), ("customer", ["a", "b"], "#123456")),
    "path of a global activity": scheme(("activity", ["a", "b"], "#123456")),
    "path with a number": scheme(("customer", [7], "#123456")),
    "path with an empty name": scheme(("customer", [""], "#123456")),
    "path as a text": scheme(("customer", "a", "#123456")),
    "wrong color": scheme(("customer", ["a"], "red")),
    "color as a number": scheme(("customer", ["a"], 123456)),
    "deep": "format: 1\ncolors:\n          - a\n",
    "deep lists": "format: 1\ncolors:\n- - a\n",
    "anchor": "format: &a 1\ncolors: []\n",
    "anchor at the start": "&a\nformat: 1\n",
    "tag": "!php/object a\n",
    "too large": "format: 1\ncolors: []\n" + "#" * 524288,
}

# The name, the user, the SQL before, and the steps: the address, the fields and
# the headers. A text in place of a step is SQL.
CASES = [
    ("overview", "boss", "", [(PAGE, None, {})]),
    ("overview in German", "boss", "", [("/de/admin/farbfaecher", None, {})]),
    *((f"page {page}", "boss", "", [(f"{PAGE}?page={page}", None, {})]) for page in ("2", "0", "-1", "x", "99")),
    ("overview of a team lead", "lead", "", [(PAGE, None, {})]),
    ("overview of a user", "worker", "", [(PAGE, None, {}), (PAGE + "/export", None, {}), (SUGGEST + "type=customer", None, JSON)]),
    ("settings", "boss", setting(threshold=30, window_days=30, strategy="distinct", palette="free", include_hidden=1, color_blind=1, update_check=0),
     [(PAGE, None, {}), (PLAN % ("all", "distinct"), None, {})]),
    ("settings out of range", "boss", setting(threshold=100, window_days=1, strategy="x", palette="x", palette_size=999), [(PAGE, None, {})]),
    ("limited palette", "boss", setting(palette_size=12), [(PAGE, None, {}), (PLAN % ("all", "hierarchical"), None, {})]),
    ("limited free palette", "boss", setting(palette="free", palette_size=40, color_blind=1),
     [(PAGE, None, {}), (PLAN % ("clashes", "hierarchical"), None, {}), (PLAN % ("all", "distinct"), None, {})]),
    ("palette of the settings", "boss", "INSERT INTO kimai2_configuration (name, value) VALUES ('theme.color_choices',"
     " 'Red|#cc241d,Green|#98971a,Yellow|#d79921,Blue|#458588,Purple|#b16286,Aqua|#689d6a,Orange|#d65d0e,Gray|#928374');",
     [(PAGE, None, {}), (PLAN % ("all", "hierarchical"), None, {}), (PLAN % ("all", "distinct"), None, {})]),
    *((f"plan {scope} {strategy}", "boss", "", [(PLAN % (scope, strategy), None, {})])
      for scope in ("clashes", "missing", "all") for strategy in ("hierarchical", "distinct")),
    ("plan with hidden ones", "boss", setting(include_hidden=1), [(PLAN % ("all", "hierarchical"), None, {})]),
    ("plan in German", "boss", "", [("/de/admin/farbfaecher/plan", None, {})]),
    ("plan with wrong values", "boss", "", [(PLAN % ("x", "distinct"), None, {}), (PLAN % ("all", "y"), None, {}), (PAGE + "/plan?scope[]=all", None, {})]),
    ("plan without clashes", "boss", "DELETE FROM kimai2_timesheet WHERE id >= 9000; DELETE FROM kimai2_activities WHERE id > 3; DELETE FROM kimai2_projects WHERE id > 3;"
     "DELETE FROM kimai2_customers WHERE id > 3;" + setting(threshold=2), [(PAGE, None, {}), (PLAN % ("clashes", "distinct"), None, {})]),
    ("export", "boss", "", [(PAGE + "/export", None, {})]),
    ("export without colors", "boss", "UPDATE kimai2_customers SET color = NULL; UPDATE kimai2_projects SET color = NULL;"
     "UPDATE kimai2_activities SET color = NULL;", [(PAGE + "/export", None, {})]),
    ("apply, undo and the same again", "boss", "", [
        (PLAN % ("clashes", "hierarchical"), None, {}), (APPLY, ALL, JSON), (PAGE, None, {}), (HISTORY, None, {}), (UNDO, {}, JSON),
        (UNDO, {}, JSON), (APPLY, ALL, JSON), (HISTORY, None, {})]),
    ("apply a part", "boss", "", [
        (PLAN % ("all", "distinct"), None, {}), (APPLY, {"ids[]": ["customer:901", "project:902", "activity:9999", "x"]}, {}), (HISTORY, None, {})]),
    ("apply nothing", "boss", "", [(PLAN % ("all", "distinct"), None, {}), (APPLY, {}, JSON), (UNDO, {}, JSON)]),
    ("locked after the plan", "boss", "", [
        (PLAN % ("all", "distinct"), None, {}),
        "INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (901, 'farbfaecher_locked', '1', 0);"
        "DELETE FROM kimai2_activities WHERE id = 902;", (APPLY, ALL, JSON),
        "INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (903, 'farbfaecher_locked', '1', 0);"
        "UPDATE kimai2_projects SET color = '#010203' WHERE id = 901; UPDATE kimai2_projects SET color = NULL WHERE id = 902;"
        "DELETE FROM kimai2_activities WHERE id = 903;", (HISTORY, None, {}), (RESTORE, {}, JSON), (HISTORY, None, {}), (UNDO, {}, {})]),
    ("restore", "boss", "", [
        (PLAN % ("missing", "hierarchical"), None, {}), (APPLY, ALL, {}), (PAGE, None, {}), (RESTORE, {}, {}), (HISTORY, None, {}), (RESTORE, {}, JSON)]),
    ("six plans", "boss", "", [(PLAN % ("all", "distinct"), None, {}), *([(PLAN % ("missing", "distinct"), None, {})] * 2), (APPLY, ALL, JSON)]),
    ("unknown names", "boss", "", [
        (PAGE + "/apply/0123456789ab", {}, JSON), (PAGE + "/apply/0123456789ab", {}, {}), (PAGE + "/apply/x", {}, JSON),
        (PAGE + f"/undo/{UNKNOWN}", {}, JSON), (PAGE + f"/restore/{UNKNOWN}", {}, JSON), (PAGE + f"/history/{UNKNOWN}", None, {}),
        (PAGE + "/history/x", None, {}), (PAGE + "/restore/x", {}, {})]),
    ("wrong token", "boss", "", [
        (PAGE + f"/{action}", {"_token": "wrong"}, headers) for action in ("apply/0123456789ab", f"undo/{UNKNOWN}", f"restore/{UNKNOWN}")
        for headers in (JSON, {})]),
    ("wrong method", "boss", "", [(PAGE + "/import", None, {}), (PAGE + "/apply/0123456789ab", None, {}), (PAGE, {}, {})]),
    ("undo of another user", "boss", "", [(PAGE + "/undo/x", {}, JSON)]),
    *((f"import {name}", "boss", "", [(PAGE + "/import", content, {}), *([(APPLY, ALL, JSON), (HISTORY, None, {})] if name == "good" else [])])
      for name, content in FILES_TO_SEND.items()),
    ("import for a script", "boss", "", [(PAGE + "/import", "text", JSON), (PAGE + "/import", {}, JSON), (PAGE + "/import", {}, {})]),
    ("suggest", "boss", "", [(SUGGEST + query, None, JSON) for query in (
        "", "type=team", "type[]=customer", "type=customer", "type=customer&id=901&color=%233987e5", "type=customer&id=901&color=3987e5", "type=customer&id=x&color=%23d2d6de",
        "type=customer&id=9999&name=New&parent=901", "type=project&parent=901&color=%233987e5", "type=project&id=901&color=%233987e5",
        "type=project&id=901&parent=&color=%233a8ae0", "type=project&id=901&parent=903&color=%23e53935", "type=activity&color=%23fff",
        "type=activity&id=902&color=%233987e6", "type=activity&id=902&parent=905&color=%2343a047", "type=activity&parent=901&color=%23e53935")]),
    ("suggest with hidden ones", "boss", setting(include_hidden=1, threshold=40, strategy="distinct"), [
        (SUGGEST + "type=customer&id=901&color=%233987e5", None, {}), (SUGGEST + "type=activity&color=%2300ff00", None, {})]),
]


def body_of(fields: dict | str | None) -> tuple[bytes | None, dict]:
    """A form, or a form with a file if the fields are a text."""
    if fields is None:
        return None, {}
    if isinstance(fields, dict):
        return urllib.parse.urlencode(fields, doseq=True).encode(), {}
    token, content = fields.split("\0", 1)
    border = uuid.uuid4().hex
    parts = [f'--{border}\r\nContent-Disposition: form-data; name="scheme_form[_token]"\r\n\r\n{token}\r\n',
             f'--{border}\r\nContent-Disposition: form-data; name="scheme_form[file]"; filename="a.yaml"\r\n',
             f"Content-Type: application/yaml\r\n\r\n{content}\r\n--{border}--\r\n"]
    return "".join(parts).encode(), {"Content-Type": f"multipart/form-data; boundary={border}"}


def send(browser: Browser, path: str, fields: dict | str | None, headers: dict) -> tuple[int, str, str]:
    data, kind = body_of(fields)
    request = urllib.request.Request(browser.address + path, data, headers | kind)
    try:
        answer = browser.opener.open(request)
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    page = answer.read().decode(errors="replace")
    if "attachment" in (answer.headers.get("Content-Disposition") or ""):
        page = f"{answer.headers['Content-Type']} {answer.headers['Content-Disposition']}\n{page}"
    return answer.status, target, page


def stable(page: str) -> str:
    """The page without random names and without the time."""
    page = re.sub(r"(?s)<(style|script)\b.*?</\1>", "", page)
    page = re.sub(r"backup-\d{8}-\d{6}-[0-9a-f]{6}", "BACKUP", page)
    page = re.sub(r"(/apply\\?/)[0-9a-f]{12}", r"\1PLAN", page)
    # Symfony 8, which the port uses, writes an empty map without spaces.
    page = page.replace("colors: {  }", "colors: {}")
    page = re.sub(r"\b\d{1,2}:\d\d(?:\s[AP]M)?", "TIME", page)
    return re.sub(r'((?:token|value)="|"token":")[\w.-]{40,}"', r'\1TOKEN"', page)


def run(browser: Browser, steps: list) -> tuple[int, str, str]:
    """All steps of a case, with the colors after each change."""
    start = browser.get(PAGE)[2]
    token = re.search(r'name="scheme_form\[_token\]"[^>]*value="([^"]+)"', start)
    form_token = token[1] if token else ""
    places = {name: f"{PAGE}/{name}/none" for name in (APPLY, UNDO, RESTORE, HISTORY)}
    kit_token, keys, shown = "none", [], []
    for step in steps:
        if isinstance(step, str):
            sql(step)
            continue
        path, fields, headers = step
        path = places.get(path, path)
        if fields == ALL:
            fields = {"ids[]": keys}
        if isinstance(fields, str):
            fields = f"{form_token}\0{fields}"
        elif fields is not None and "_token" not in fields:
            fields = {"_token": kit_token, **fields}
        status, target, page = send(browser, path, fields, headers)
        shown += [f"{status} {target}", stable(page)]
        if fields is not None:
            shown.append(sql(ROWS))
        if status == 302 and "/login" not in target:
            page = browser.get(target)[2]
            shown.append(stable(page))
        if found := re.search(r"/apply/[0-9a-f]{12}", page):
            places[APPLY] = PAGE + found[0]
            chosen = re.search(r'data-farbfaecher-preselect="([^"]*)"', page)
            keys = json.loads(html.unescape(chosen[1])) if chosen else []
            found = re.search(r'name="_token"[^>]*value="([^"]+)"|data-kpu-token="([^"]+)"', page)
            kit_token = (found[1] or found[2]) if found else kit_token
        elif found := re.search(r'data-kpu-token="([^"]+)"', page):
            kit_token = found[1]
        if found := re.search(r"backup-\d{8}-\d{6}-[0-9a-f]{6}", page):
            places |= {name: f"{PAGE}/{name}/{found[0]}" for name in (UNDO, RESTORE, HISTORY)}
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
                change(START + before)
                browser = Browser(address, "")
                browser.opener = sign_in(address, user, passwords[user])
                answers.append(run(browser, steps))
            results.append(is_same(name, answers))
    finally:
        change(RESET)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
