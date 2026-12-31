#!/usr/bin/env python3
"""Compares the timers of work and breaks.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/pomodoro/compare/timer.py [CASE ...]

The variables are those of `compare/two_factor.py`. Each case starts with the
same database for each server. It compares the answers, and the records and the
settings of the user after each step.
"""

import os
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change, sql  # noqa: E402
from sign_in import forms, new_clients  # noqa: E402
from two_factor import TwoFactorComparison  # noqa: E402

PAGE = "/en/focus"
BREAK = "/en/focus/break"
ACTIVE = "/en/focus/active"
DURATION = "/en/focus/default-duration/"
FIELD = re.compile(r'name="((form|break)\[_token\])"[^>]*value="([^"]*)"')
SCRIPT = re.compile(r"(durationToken = ')([^']*)")
# Symfony 8 hides the empty choice of a field that must have a value.
HIDDEN = re.compile(r'(<option value="") hidden="hidden"')
# The clock of a record that runs.
CLOCK = re.compile(r"\b\d+:\d\d(:\d\d)?( [AP]M)?\b|\b20\d\d-\d\d-\d\dT[\d:+-]+|(?<=data-since=\")[^\"]*")
ROWS = """
SELECT id, user, project_id, activity_id, end_time IS NULL AS runs, description, billable, category,
  ABS(TIMESTAMPDIFF(SECOND, start_time, UTC_TIMESTAMP())) < 120 AS begins_now, SECOND(start_time) = 0 AS is_full_minute,
  ABS(TIMESTAMPDIFF(SECOND, end_time, UTC_TIMESTAMP())) < 120 AS ends_now
FROM kimai2_timesheet WHERE id >= 1000 ORDER BY id;
SELECT * FROM kimai2_timesheet_tags WHERE timesheet_id >= 1000 ORDER BY 1, 2;
SELECT user_id, name, value FROM kimai2_user_preferences WHERE name LIKE 'pomodoro%' ORDER BY 1, 2;
"""
RESET = """
UPDATE kimai2_timesheet SET end_time = start_time, duration = 0 WHERE end_time IS NULL;
DELETE FROM kimai2_timesheet WHERE id >= 1000;
ALTER TABLE kimai2_timesheet AUTO_INCREMENT = 1000;
DELETE FROM kimai2_tags WHERE id > 2;
ALTER TABLE kimai2_tags AUTO_INCREMENT = 3;
DELETE FROM kimai2_user_preferences WHERE name LIKE 'pomodoro%';
DELETE FROM kimai2_activities WHERE id >= 50; DELETE FROM kimai2_projects WHERE id >= 50;
DELETE FROM kimai2_customers WHERE id >= 50;
"""
PLACE = """
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, billable)
  VALUES (50, 'Internal', 1, 'DE', 'EUR', 'Europe/Berlin', 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities)
  VALUES (50, 50, 'Pomodoro', 1, 0, 0, 1, 1);
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, billable)
  VALUES (50, 50, 'Break', 1, 0, 0, 1);
"""
# The time of the work is over.
LATER = '''UPDATE kimai2_sessions SET data = REPLACE(data, '"deadline";i:17', '"deadline";i:16');'''
WORK = {"project": "1", "activity": "1", "description": "Text", "tags": "urgent,new one", "minutes": "25"}
REST = {"minutes": "5"}


def setting(name, value):
    return f"INSERT INTO kimai2_configuration (name, value) VALUES ('{name}', '{value}');"


def last(value):
    return f"INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'pomodoro_last_focus', '{value}');"


def denied(name, role="ROLE_USER"):
    return ("INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) "
            f"SELECT id, '{name}', 0 FROM kimai2_roles WHERE name = '{role}';")


def work(**fields):
    return PAGE, "form", {**WORK, **fields}, {}


ROUND = [work(), ACTIVE, PAGE, work(), (BREAK, "break", REST, {"focusId": "1000"}), LATER, ACTIVE, PAGE,
         (BREAK, "break", REST, {"focusId": "1"}), (BREAK, "break", {"minutes": "0"}, {"focusId": "1000"}),
         (BREAK, "break", REST, {"focusId": "1000"}), ACTIVE, PAGE, (PAGE, "form", WORK, {"breakId": "1000"}),
         (PAGE, "form", WORK, {"breakId": "1001"}), ACTIVE, PAGE]
# The changes of the database, the user and the steps: SQL, the path of a page, or a path with a form, its fields and
# the fields beside it.
CASES = {
    "round": (PLACE, "worker", ROUND),
    "rounded": (PLACE + setting("timesheet.rounding.default.end", "30") + setting("timesheet.rounding.default.mode", "ceil"),
                "worker", ROUND),
    "punch": (PLACE + setting("timesheet.mode", "punch"), "worker", [PAGE, work(), ACTIVE]),
    "another mode": (PLACE + setting("timesheet.mode", "duration_fixed_begin"), "worker", [
        PAGE, work(), (BREAK, "break", REST, {})]),
    "wrong fields": ("", "worker", [
        *(work(minutes=text) for text in ["", "0", "000", "abc", "1.5", "-5", "99999999999999", "9999999999999999999999",
                                          " 7a", "٣"]),
        work(project=""), work(activity=""), work(project="", activity=""), work(project="3"), work(project="99"),
        work(activity="3"), work(_token="x"), (PAGE, "form", {}, {}), (PAGE, None, {}, {}), work(extra="a"),
        (PAGE, "form", WORK, {"breakId": "5"}), (PAGE, "form", WORK, {"breakId": ""}), work(minutes=" 0012 "), ACTIVE]),
    "no place": ("", "worker", [PAGE, (BREAK, "break", REST, {}), BREAK]),
    "two places": (PLACE + "INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, billable) "
                   "VALUES (51, 50, 'Break', 1, 0, 0, 1);", "worker", [PAGE]),
    "hidden place": (PLACE + "UPDATE kimai2_customers SET visible = 0 WHERE id = 50;", "worker", [PAGE]),
    "place that ended": (PLACE + "UPDATE kimai2_projects SET end = '2026-01-01' WHERE id = 50;", "worker", [PAGE]),
    "break first": (PLACE, "worker", [(BREAK, "break", REST, {}), ACTIVE, PAGE, work(), (PAGE, "form", WORK, {"breakId": "1000"})]),
    "durations": (PLACE, "worker", [
        *((f"{DURATION}focus", "duration", {}, {"minutes": text}) for text in ["", "0", "x", "0050", "1440"]),
        (f"{DURATION}break", "duration", {}, {"minutes": "17"}), (f"{DURATION}focus", None, {}, {"minutes": "9"}),
        (f"{DURATION}other", "duration", {}, {"minutes": "9"}), PAGE, f"{DURATION}focus"]),
    "query": ("", "worker", [f"{PAGE}?begin=2020-01-01&project=1&from=2020-01-01&description=x",
                             (f"{PAGE}?begin=2020-01-01&project=1&from=2020-01-01", "form", WORK, {}), ACTIVE]),
    **{f"last {text}": (last(text), "worker", [PAGE]) for text in [
        "100:1:1", "100:2:3", "100:3:1", "999:1:2", "100", "1:1:1", "100:1", "", "x", ":::", "100:1:3", "100:1:1:1"]},
    "a language": (PLACE, "worker", ["/de/focus", "/de/focus/active"]),
    "no right to stop": (PLACE + denied("stop_own_timesheet"), "worker", [
        work(), ACTIVE, PAGE, LATER, (BREAK, "break", REST, {"focusId": "1000"})]),
    "no right to start": (denied("start_own_timesheet"), "worker", [
        PAGE, ACTIVE, work(), (f"{DURATION}focus", "duration", {}, {"minutes": "9"}), "/en/timesheet/"]),
    "a needed text": (PLACE + setting("timesheet.rules.require_activity", "0"), "worker", [work(activity="")]),
    "two run": (PLACE + setting("timesheet.active_entries.hard_limit", "3") + "UPDATE kimai2_timesheet SET end_time = NULL "
                "WHERE id IN (100, 101) AND user = 2;", "worker", [PAGE, ACTIVE, work()]),
}


class TimerComparison(TwoFactorComparison):
    def view(self, client, answer):
        text = CLOCK.sub("CLOCK", super().view(client, answer[:3]))
        text = SCRIPT.sub(r"\1TOKEN", FIELD.sub(r'name="\1" value="TOKEN"', text))
        return HIDDEN.sub(r"\1", text) + "\n" + answer[3]


def run(client, step, tokens):
    """One step in a browser."""
    if step == LATER:
        sql(step)
        return 0, [], "", ""
    if isinstance(step, str):
        answer = client.request("GET", step)
        if answer[0] == 200:
            for name, _, value in FIELD.findall(answer[2]):
                tokens[name] = value
            if found := SCRIPT.search(answer[2]):
                tokens["duration"] = re.sub(r"\\u([0-9a-fA-F]{4})", lambda code: chr(int(code[1], 16)), found[2])
    else:
        path, form, fields, more = step
        sent = {f"{form}[{name}]": value for name, value in fields.items()} | more
        if form == "duration":
            sent["_token"] = tokens.get("duration", "")
        elif form:
            sent.setdefault(f"{form}[_token]", tokens.get(f"{form}[_token]", ""))
        answer = client.request("POST", path, sent)
    return *answer, sql(ROWS)


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8") + RESET
    comparison = TimerComparison()
    try:
        for name in sys.argv[1:] or CASES:
            changes, user, steps = CASES[name]
            results = []
            for client in new_clients():
                change(reset + changes)
                page = client.request("GET", "/en/login")
                client.request("POST", "/en/login_check", forms([client], [page], user, accounts[user])[0])
                tokens = {}
                run(client, PAGE, tokens)
                results.append((client, [run(client, step, tokens) for step in steps]))
            clients, answers = zip(*results)
            for number, pair in enumerate(zip(*answers)):
                step = steps[number]
                path = step if isinstance(step, str) else f"{step[0]} {step[2]}"
                comparison.check(f"{name} {number}", clients, pair)
                if os.environ.get("SHOW"):
                    print(name, number, path[:80], pair[0][0], pair[0][2][:150].replace("\n", " "))
    finally:
        change(reset)
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
