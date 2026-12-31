#!/usr/bin/env python3
"""Compares the change to another user and back.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/switch-user/compare/switch.py

The variables are those of `compare/two_factor.py`.
"""

import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

HOME = "/en/homepage"
TIMES = "/en/timesheet/"
USERS = "/en/admin/switch-user"


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8"))
    comparison = TwoFactorComparison()

    boss = Flow(comparison, "boss", accounts, "boss")
    boss.sign_in()
    boss.get(f"{HOME}?_switch_user=nobody", "unknown user")
    boss.get(f"{HOME}?_switch_user=_exit", "exit without another user")
    boss.get(f"{TIMES}?page=1&_switch_user=worker", "to the worker")
    for path in [TIMES, USERS, "/en/profile/worker", "/en/profile/boss", "/api/users/me"]:
        boss.get(path, f"as the worker: {path}")
    boss.get("/api/users/me?_switch_user=_exit", "the API ignores the parameter")
    boss.get(f"{HOME}?_switch_user=worker", "the same user again")
    boss.get(f"{HOME}?_switch_user=lead", "to the lead")
    boss.get(TIMES, "as the lead")
    boss.get(f"/en/about?_switch_user=_exit", "back")
    boss.get(TIMES, "as the boss again")
    boss.get(f"{HOME}?_switch_user=lead", "to the lead again")
    boss.get("/en/logout", "sign out as the lead")
    boss.get(TIMES, "after the end")

    for name in ["lead", "worker"]:
        flow = Flow(comparison, name, accounts, name)
        flow.get(f"{HOME}?_switch_user=boss", "without a sign-in")
        flow.sign_in()
        flow.get(f"{HOME}?_switch_user=boss", "no permission")
        flow.get(f"{HOME}?_switch_user=nobody", "no permission, unknown user")
        flow.get(TIMES)
        flow.get(USERS)
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
