#!/usr/bin/env python3
"""Compares what the time zone of the browser changes.

    COMPARE_USERS=worker:password,lead:password,boss:password \\
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \\
        python3 plugins/host-timezone/compare/cookie.py

The variables are those of `compare/two_factor.py`.
"""

import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, change, sql  # noqa: E402
from two_factor import Flow, TwoFactorComparison  # noqa: E402

TIMES = "/en/timesheet/"
ZONES = ["Asia/Tokyo", "Asia/Calcutta", "Nowhere/City", "../../etc/passwd", "", "%20Europe/Berlin%20", "UTC", "GMT", "+02:00"]
# A clock that runs has other seconds on each server.
STOPPED = "UPDATE kimai2_timesheet SET end_time = start_time WHERE end_time IS NULL;"
SELECT = "SELECT value FROM kimai2_user_preferences WHERE user_id = 2 AND name = 'timezone';"


def start(is_on):
    change("DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND name IN ('timezone', 'follow_host_timezone');"
           "INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timezone', 'America/New_York'), "
           f"(2, 'follow_host_timezone', '{is_on}');")


def main():
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8") + STOPPED)
    comparison = TwoFactorComparison()
    is_same = True
    for is_on, zones in [(1, ZONES), (0, ZONES[:1])]:
        for zone in zones:
            stored = []
            flow = Flow(comparison, f"{is_on} {zone!r}", accounts)
            start(is_on)
            flow.sign_in()
            # Each server gets the old row, because they have one database.
            for client in flow.clients:
                start(is_on)
                client.cookies["kimai_client_tz"] = zone
                client.answer = client.request("GET", TIMES)
                stored.append(sql(SELECT).splitlines()[-1])
            comparison.check(f"{flow.name}: page", flow.clients, [client.answer for client in flow.clients])
            print(zone or "-", *(client.answer[0] for client in flow.clients), *stored)
            is_same = is_same and stored[0] == stored[1]
    start(0)
    return comparison.report() or (0 if is_same else 1)


if __name__ == "__main__":
    sys.exit(main())
