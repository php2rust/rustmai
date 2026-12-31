#!/usr/bin/env python3
"""Compares the sign-in with the name from a trusted server.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/loopback-auth/compare/loopback.py

The variables are those of `compare/two_factor.py`. Start the port with
`LOOPBACK_AUTH_USER_HEADER=X-Remote-User`. Apache gives the same header to
Kimai with `SetEnvIf X-Remote-User "^(.+)$" REMOTE_USER=$1`, and Kimai has the
address of the script in `LOOPBACK_AUTH_TRUSTED_IPS`.
"""

import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

HOME = "/en/homepage"
TIMES = "/en/timesheet/"
API = "/api/users/me"


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8")
           + "UPDATE kimai2_timesheet SET end_time = start_time WHERE end_time IS NULL;"
           + "INSERT INTO kimai2_users (username, email, password, enabled, roles, system_account) "
             "VALUES ('gone', 'gone@example.com', 'x', 0, '[]', 0);")
    comparison = TwoFactorComparison()
    flow = Flow(comparison, "worker", accounts)
    flow.get(TIMES, "no name")
    flow.get(TIMES, "a name", {"X-Remote-User": "worker"})
    flow.get(TIMES, "the same name", {"X-Remote-User": "worker"})
    flow.get(API, "API", {"X-Remote-User": "worker"})
    flow.get(TIMES, "the session without a name")
    flow.get(TIMES, "another name", {"X-Remote-User": "lead"})
    flow.get(API, "the API as the lead")
    flow.get(TIMES, "an unknown name", {"X-Remote-User": "nobody"})
    flow.get(TIMES, "after the unknown name")
    flow.get("/en/logout", "end", {"X-Remote-User": "lead"})
    for name in ["nobody", "gone", "lead@example.com"]:
        flow = Flow(comparison, f"other {name}", accounts)
        flow.get(HOME, None, {"X-Remote-User": name})
        flow.get("/en/login", None, {"X-Remote-User": name})
    flow = Flow(comparison, "only the API", accounts)
    flow.get(API, None, {"X-Remote-User": "worker"})
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
