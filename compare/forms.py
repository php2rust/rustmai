#!/usr/bin/env python3
"""Submits the forms to Kimai and to the port.

    COMPARE_USERS=worker:password,lead:password,boss:password \
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 compare/forms.py [NAME ...]

Each file `NAME.json` in `compare/forms` has a list of submissions, and the
file `NAME.sql` next to it, if there is one, changes the settings first. A
submission opens a form as a browser does, changes some of its fields and
sends it. `plain_fields` has the fields whose name does not start with that of
the form. The script compares the answer, the page after a redirect and the
rows of the database, and it brings the rows back after each submission. The
key `action` is an address in place of that of the form, `then` has the fields
of the form on the next page, `opens` has the pages that the browser opens
at the end, and `signs_in` is true for an action that a
remember-me cookie does not permit. `denied` is true for a submission that must
not reach its form or its action, and `settings` for one that changes the
settings, which Kimai also keeps in its cache. The script reports each other submission that
ends at a closed page, because two equal refusals say nothing about the form.
In place of a form, `json` has the values
that a script sends to `action` with the token of the page. A page without a
form can have a token for its script: `token` is the expression that finds it, and
`plain_fields` and `action` have it as `{token}`. The text
`{password:worker}` in a field stands for the password of this account. See
`scenarios.py` for the variables; `SHOW=1` also prints the errors and the new
rows of Kimai, and `MORE_TABLES` has the tables of plugins. Use only a test database.
"""

import datetime
import html.parser
import json
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

from scenarios import FILES as SCENARIOS
from scenarios import RANDOM_ID, SERVERS, Browser, change, is_same, sign_in, sql
from signed_in import remember_me

FILES = pathlib.Path(__file__).resolve().parent / "forms"
PASSWORD = re.compile(r"\{password:(\w+)\}")
# A setting with the time of the submission.
STORED_TODAY = re.compile(datetime.datetime.now(datetime.UTC).strftime(r"%Y-%m-%d") + r"T\d\d:\d\d:\d\d\+00:00")
# The tables that a submission changes, with their parents first.
TABLES = ["kimai2_users", "kimai2_roles", "kimai2_roles_permissions", "kimai2_tags", "kimai2_teams", "kimai2_users_teams",
          "kimai2_customers", "kimai2_customers_meta", "kimai2_customers_teams",
          "kimai2_customers_comments", "kimai2_invoice_templates", "kimai2_invoices", "kimai2_invoices_meta", "kimai2_projects", "kimai2_projects_meta", "kimai2_projects_teams",
          "kimai2_projects_comments",
          "kimai2_activities", "kimai2_activities_meta", "kimai2_activities_teams",
          "kimai2_customers_rates", "kimai2_projects_rates", "kimai2_activities_rates",
          "kimai2_timesheet", "kimai2_timesheet_tags", "kimai2_timesheet_meta",
          "kimai2_user_preferences", "kimai2_bookmarks", "kimai2_access_token",
          "kimai2_configuration", "kimai2_export_templates"]
# These tables have no generated id.
JOIN_TABLES = {"kimai2_timesheet_tags", "kimai2_customers_teams", "kimai2_projects_teams", "kimai2_activities_teams"}
# To delete the rows of this table is to delete rows of tables that are not in the list.
USERS = "kimai2_users"
# The target of an answer whose page does not have the form.
NO_FORM = "(no form)"
# The page that changes the settings.
SETTINGS = "/admin/system-config/"
ROWS = r"""
SELECT id, name FROM kimai2_roles ORDER BY id;
SELECT id, role_id, permission, allowed FROM kimai2_roles_permissions ORDER BY id;
SELECT id, username, email, LEFT(password, 7) AS password, alias, enabled, title, avatar, roles, auth, color, account,
  system_account, supervisor_id, totp_enabled,
  IF(TIMESTAMPDIFF(MINUTE, password_requested_at, UTC_TIMESTAMP()) IN (0, 1), 'now', password_requested_at) AS password_requested_at,
  IF(TIMESTAMPDIFF(MINUTE, signature_date, UTC_TIMESTAMP()) IN (0, 1), 'now', signature_date) AS signature_date,
  IF(TIMESTAMPDIFF(MINUTE, registration_date, UTC_TIMESTAMP()) IN (0, 1), 'now', registration_date) AS registration_date
FROM kimai2_users ORDER BY id;
SELECT id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat,
  invoice_filename, payment_date, comment FROM kimai2_invoices ORDER BY id;
SELECT id, invoice_id, name, value, visible FROM kimai2_invoices_meta ORDER BY id;
SELECT id, name, title, company, address, due_days, vat, calculator, number_generator, renderer, payment_terms, vat_id,
  contact, payment_details, language, customer_id FROM kimai2_invoice_templates ORDER BY id;
SELECT id, name, color, visible FROM kimai2_tags ORDER BY id;
SELECT id, `user`, activity_id, project_id,
  IF(TIMESTAMPDIFF(MINUTE, start_time, UTC_TIMESTAMP()) IN (0, 1), 'now', start_time) AS start_time, end_time, duration, description, rate,
  fixed_rate, hourly_rate, exported, timezone, internal_rate, billable, category, date_tz, `break`,
  TIMESTAMPDIFF(MINUTE, modified_at, UTC_TIMESTAMP()) < 2 AS is_modified_now
FROM kimai2_timesheet WHERE id < 100 OR id > 180 ORDER BY id;
SELECT timesheet_id, tag_id FROM kimai2_timesheet_tags WHERE timesheet_id < 100 OR timesheet_id > 180
ORDER BY 1, 2;
SELECT timesheet_id, name, value, visible FROM kimai2_timesheet_meta WHERE timesheet_id < 100 OR timesheet_id > 180 ORDER BY 1, 2;
SELECT id, name, number, comment, visible, billable, company, vat_id, contact, address, country, language, currency,
  phone, fax, mobile, email, homepage, timezone, color, budget, time_budget, budget_type, invoice_template_id,
  invoice_text, address_line1, address_line2, address_line3, postcode, city, invoice_email, buyer_reference,
  TIMESTAMPDIFF(MINUTE, created_at, UTC_TIMESTAMP()) < 2 AS is_created_now
FROM kimai2_customers ORDER BY id;
SELECT customer_id, team_id FROM kimai2_customers_teams ORDER BY 1, 2;
SELECT id, name, color FROM kimai2_teams ORDER BY id;
SELECT id, user_id, team_id, teamlead FROM kimai2_users_teams ORDER BY id;
SELECT id, customer_id, name, number, comment, visible, billable, order_number, order_date, start, end, locked_until,
  timezone, color, budget, time_budget, budget_type, invoice_text, global_activities,
  TIMESTAMPDIFF(MINUTE, created_at, UTC_TIMESTAMP()) < 2 AS is_created_now
FROM kimai2_projects ORDER BY id;
SELECT project_id, team_id FROM kimai2_projects_teams ORDER BY 1, 2;
SELECT id, project_id, name, number, comment, visible, billable, color, budget, time_budget, budget_type, invoice_text,
  TIMESTAMPDIFF(MINUTE, created_at, UTC_TIMESTAMP()) < 2 AS is_created_now
FROM kimai2_activities ORDER BY id;
SELECT activity_id, team_id FROM kimai2_activities_teams ORDER BY 1, 2;
SELECT id, project_id, name, value, visible FROM kimai2_projects_meta ORDER BY id;
SELECT id, activity_id, name, value, visible FROM kimai2_activities_meta ORDER BY id;
SELECT id, customer_id, created_by_id, message, pinned,
  IF(TIMESTAMPDIFF(MINUTE, created_at, UTC_TIMESTAMP()) IN (0, 1), 'now', created_at) AS created_at
FROM kimai2_customers_comments ORDER BY id;
SELECT id, user_id, customer_id, rate, fixed, internal_rate FROM kimai2_customers_rates ORDER BY id;
SELECT id, project_id, created_by_id, message, pinned,
  IF(TIMESTAMPDIFF(MINUTE, created_at, UTC_TIMESTAMP()) IN (0, 1), 'now', created_at) AS created_at
FROM kimai2_projects_comments ORDER BY id;
SELECT id, user_id, project_id, rate, fixed, internal_rate FROM kimai2_projects_rates ORDER BY id;
SELECT id, user_id, activity_id, rate, fixed, internal_rate FROM kimai2_activities_rates ORDER BY id;
SELECT user_id, name, value FROM kimai2_user_preferences ORDER BY id;
SELECT id, user_id, LENGTH(token) AS length, name,
  IF(TIMESTAMPDIFF(MINUTE, last_usage, UTC_TIMESTAMP()) IN (0, 1), 'now', last_usage) AS last_usage, expires_at
FROM kimai2_access_token ORDER BY id;
SELECT id, name, value FROM kimai2_configuration ORDER BY id;
SELECT id, title, renderer, language, columns, options FROM kimai2_export_templates ORDER BY id;
SELECT user_id, type, name, content FROM kimai2_bookmarks WHERE type IN ('favorite', 'dashboard', 'columns') ORDER BY 1, 2, 3;
"""
if os.environ.get("EXAMPLE_PLUGIN"):
    # Both servers have the example plugin, which writes the name of each event.
    TABLES.append("kimai2_ext_example")
    ROWS += "SELECT id, name, records, other FROM kimai2_ext_example ORDER BY id;"


def shown(column: str, kind: str) -> str:
    """The SQL for a value: without the time of the request, measured times and the address of the client."""
    if kind == "datetime":
        value = f"IF(TIMESTAMPDIFF(MINUTE, `{column}`, UTC_TIMESTAMP()) IN (0, 1), 'now', `{column}`)"
    elif column.endswith("_ms") or column == "ip":
        value = f"`{column}` IS NULL"
    else:
        value = f"`{column}`"
    return f"{value} AS `{column}`"


for table in filter(None, os.environ.get("MORE_TABLES", "").split(",")):
    # The tables of other plugins.
    TABLES.append(table)
    columns = [line.split("\t")[:2] for line in sql(f"SHOW COLUMNS FROM {table};").splitlines()[1:]]
    ROWS += "SELECT " + ", ".join(shown(*column) for column in columns) + f" FROM {table} ORDER BY 1, 2;"
FORM = "timesheet_edit_form"
# The status that the port has for a page of a later phase.
NOT_PORTED = 501
# The time of a record that starts now.
NOW = re.compile(f'(data-since="{datetime.datetime.now(datetime.UTC):%Y-%m-%d}T|<td>{datetime.datetime.now(datetime.UTC):%d.%m.%Y} [0-9:]{{5}}:)[0-9:]{{2,8}}')

# A token in an answer for a script.
TOKEN = re.compile(r'"token":"[^"]+"')
# A new token for the API, and the picture of its QR code.
ACCESS_TOKEN = re.compile(r"kimai_[0-9a-f]{25}\b")
PICTURE = re.compile(r"data:image/png;base64,[A-Za-z0-9+/=]+")


class Fields(html.parser.HTMLParser):
    """The fields that a browser sends for the form with a name."""

    def __init__(self, name: str):
        super().__init__()
        self.name = name
        self.fields: list[tuple[str, str]] = []
        self.action: str | None = None
        self.is_inside = False
        self.select: str | None = None
        self.multiple: str | None = None
        self.text: str | None = None

    def handle_starttag(self, tag, attrs):
        values = {name: value or "" for name, value in attrs}
        if tag == "form":
            # A form without a name has its address in the case.
            self.is_inside = self.name in (values.get("name"), values.get("action"))
            if self.is_inside:
                self.action = values.get("action", "")
        if not self.is_inside:
            return
        name = values.get("name", "")
        if "disabled" in values and tag != "option":
            # A browser does not send these fields.
            return
        if tag == "input" and name:
            kind = values.get("type")
            if kind not in ("checkbox", "radio") or "checked" in values:
                self.fields.append((name, values.get("value", "")))
        elif tag == "select":
            self.select = None if "multiple" in values else name
            self.multiple = name if "multiple" in values else None
        elif tag == "option" and "selected" in values:
            if self.select:
                self.fields.append((self.select, values.get("value", "")))
                self.select = None
            elif self.multiple:
                self.fields.append((self.multiple, values.get("value", "")))
        elif tag == "textarea":
            self.text = name
            self.fields.append((name, ""))

    def handle_data(self, data):
        if self.text is not None:
            name, value = self.fields[-1]
            self.fields[-1] = (name, (value + data).removeprefix("\n"))

    def handle_endtag(self, tag):
        if tag == "form":
            self.is_inside = False
        elif tag == "textarea":
            self.text = None
        elif tag == "select" and self.is_inside and self.select:
            self.fields.append((self.select, ""))
            self.select = None


def snapshot() -> None:
    """Keeps the rows of the tables."""
    for table in TABLES:
        sql(f"DROP TABLE IF EXISTS compare_{table}; CREATE TABLE compare_{table} SELECT * FROM {table};")


def restore() -> None:
    """Brings the rows and the next ids back."""
    columns = [line.split("\t")[0] for line in sql(f"SHOW COLUMNS FROM {USERS};").splitlines()[1:]]
    values = ", ".join(f"`{column}` = VALUES(`{column}`)" for column in columns)
    changes = [f"DELETE FROM {table};" for table in reversed(TABLES) if table != USERS]
    changes.append(f"DELETE FROM {USERS} WHERE id NOT IN (SELECT id FROM compare_{USERS});"
                   f"INSERT INTO {USERS} SELECT * FROM compare_{USERS} ON DUPLICATE KEY UPDATE {values};")
    # A customer has a template, and a template has a customer.
    changes.append("SET FOREIGN_KEY_CHECKS = 0;")
    for table in TABLES:
        if table != USERS:
            changes.append(f"INSERT INTO {table} SELECT * FROM compare_{table};")
        if table not in JOIN_TABLES:
            changes.append(f"ALTER TABLE {table} AUTO_INCREMENT = 1;")
    sql("".join(changes))


def forget() -> None:
    """Removes the copies of the tables."""
    sql("".join(f"DROP TABLE IF EXISTS compare_{table};" for table in TABLES))


def request(browser: Browser, path: str, fields, headers) -> tuple[int, str, str]:
    """Sends a request and gives the status, the redirect and the page."""
    data = urllib.parse.urlencode(fields).encode() if isinstance(fields, list) else fields
    query = urllib.request.Request(browser.address + path, data, headers)
    try:
        answer = browser.opener.open(query)
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    page = NOW.sub(r"\1", answer.read().decode())
    return answer.status, target, PICTURE.sub("picture", ACCESS_TOKEN.sub("kimai_...", page))


def password(match: re.Match) -> str:
    """The password of an account."""
    return dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))[match[1]]


def submit(browser: Browser, submission: dict) -> list[tuple[int, str, str]]:
    """Opens the form, sends it and follows a redirect."""
    page = request(browser, submission["path"], None, submission.get("headers", {}))
    return send(browser, submission, page)


def send(browser: Browser, submission: dict, page) -> list[tuple[int, str, str]]:
    """Sends the form of a page and follows a redirect."""
    headers = submission.get("headers", {})
    if "json" in submission:
        # The script of the page sends this with the token of the page.
        token = re.search(r'id="permission-token" data-value="([^"]+)"', page[2])
        content = {"token": token[1] if token else "", **submission["json"]}
        body = json.dumps(content).encode()
        # Each installation gives its own numbers to the roles.
        found = sql("SELECT CONCAT('id ', id) FROM kimai2_roles WHERE name = 'ROLE_SUPER_ADMIN';")
        role = re.search(r"^id (\d+)$", found, re.MULTILINE)
        action = submission["action"].replace("{super_admin}", role[1] if role else "0")
        answer = request(browser, action, body, {"Content-Type": "application/json", **headers})
        return [(*answer[:2], TOKEN.sub('"token":"..."', answer[2]))]
    if "token" in submission:
        # The script or a link of the page sends this token.
        token = re.search(submission["token"], page[2])
        if token is None:
            return [(page[0], page[1] or NO_FORM, page[2])]
        fields = [(name, value.replace("{token}", token[1])) for name, value in submission["plain_fields"].items()]
        answers = [request(browser, submission["action"].replace("{token}", token[1]), fields, headers)]
        if answers[0][1].startswith("/"):
            answers.append(request(browser, answers[0][1], None, {}))
        return answers
    form = Fields(submission.get("form", FORM))
    form.feed(page[2])
    if form.action is None:
        # The page has no such form, thus nothing is sent.
        return [(page[0], page[1] or NO_FORM, page[2])]
    changes = {f"{form.name}[{key}]" if "[" not in key else f"{form.name}{key}": value
               for key, value in submission.get("fields", {}).items()}
    changes |= submission.get("plain_fields", {})
    fields = [field for field in form.fields if field[0] not in changes]
    for name, value in changes.items():
        values = value if isinstance(value, list) else [value]
        fields.extend((name, PASSWORD.sub(password, text)) for text in values if text is not None)
    # A form without an address goes to that of its page.
    action = submission.get("action", form.action) or submission["path"]
    answers = [request(browser, action, fields, headers)]
    if "then" in submission:
        return answers + send(browser, submission["then"], answers[0])
    if answers[0][1].startswith("/"):
        answers.append(request(browser, answers[0][1], None, {}))
    answers.extend(request(browser, path, None, {}) for path in submission.get("opens", []))
    return answers


def is_closed(answer: tuple[int, str, str]) -> bool:
    """Tells if the server refused the request or did not show the form."""
    status, target, _ = answer
    return status in (403, 404, 405) or target == NO_FORM or target.endswith("/login")


def was_refused(answers: list[tuple[int, str, str]]) -> bool:
    """Tells if one of the answers is a refusal.

    An accepted form can lead to a page that the user must not see: that page
    does not count, but the page for the sign-in does.
    """
    accepted = len(answers) > 1 and answers[-2][1] not in ("", NO_FORM) and not is_closed(answers[-2])
    return any(map(is_closed, answers[:-1] if accepted else answers))


def compare(name: str, submission: dict, accounts: dict[str, str], cookies: dict[str, str]) -> bool:
    """Compares one submission."""
    results, rows = [], []
    for address in SERVERS.values():
        user = submission.get("user", "worker")
        browser = Browser(address, cookies[user])
        if submission.get("signs_in"):
            browser.opener = sign_in(address, user, accounts[user])
        try:
            results.append(submit(browser, submission))
            rows.append(RANDOM_ID.sub("UUID", STORED_TODAY.sub("NOW", sql(ROWS))))
        finally:
            restore()
            if SETTINGS in submission["path"] or submission.get("settings"):
                # Kimai keeps the settings also in its cache.
                change("SELECT 1;")
    title = f"{name}: {submission['name']}"
    same = len(results[0]) == len(results[1])
    for step, answers in enumerate(zip(*results)):
        if step > 0 and answers[1][0] == NOT_PORTED:
            print(f"skipped   {title}, next page: not ported")
            continue
        same &= is_same(title if step == 0 else f"{title}, next page", list(answers))
    if was_refused(results[0]) != submission.get("denied", False):
        print(f"UNEXPECTED {title}: Kimai", "opens" if submission.get("denied") else "does not open", "the form or the action")
        same = False
    if rows[0] != rows[1]:
        lines = [set(text.splitlines()) for text in rows]
        print("  the database is different:")
        print(*(f"  Kimai: {line}" for line in sorted(lines[0] - lines[1])), sep="\n")
        print(*(f"  port:  {line}" for line in sorted(lines[1] - lines[0])), sep="\n")
        same = False
    if os.environ.get("SHOW"):
        errors = re.findall(r'(?s)invalid-feedback d-block"[^>]*>(.*?)</div>', results[0][-1][2])
        print("    ", [re.sub(r"\s+", " ", error).strip() for error in errors])
        print("    ", *(line for line in rows[0].splitlines()[-9:] if line.startswith("24")), sep="\n     ")
    return same


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    cookies = {user: remember_me(user, password) for user, password in accounts.items()}
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    results = []
    for name in sys.argv[1:] or sorted(file.stem for file in FILES.glob("*.json")):
        settings = FILES / f"{name}.sql"
        change(reset + (settings.read_text(encoding="utf-8") if settings.exists() else ""))
        snapshot()
        # Both servers start with the same next ids.
        restore()
        try:
            for submission in json.loads((FILES / f"{name}.json").read_text(encoding="utf-8")):
                results.append(compare(name, submission, accounts, cookies))
        finally:
            restore()
            forget()
            change(reset)
    print(f"{results.count(True)} of {len(results)} submissions are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
