#!/usr/bin/env python3
"""Compares the begin of new records with the second at which the form was opened.

The variables are those of `compare/forms.py`. The two servers have other
clocks, thus the script compares only which of the two times is stored.
"""

import datetime
import os
import pathlib
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from forms import request, restore, send, snapshot  # noqa: E402
from scenarios import FILES, SERVERS, Browser, change, sign_in, sql  # noqa: E402

MARK = "timer_seconds_begin_untouched"
FIELDS = {"customer": "1", "project": "1", "activity": "1", "end_time": ""}
CASES = [
    ("no mark", {}, {}),
    ("mark", {MARK: "1"}, {}),
    ("mark and an end", {MARK: "1"}, {"begin_time": "9:00 AM", "end_time": "10:00 AM"}),
    ("mark and another minute", {MARK: "1"}, {"begin_time": "12:01 AM"}),
    ("another minute", {}, {"begin_time": "12:01 AM"}),
]


def begin() -> datetime.datetime:
    """The begin of the newest record, in UTC."""
    lines = sql("SELECT start_time FROM kimai2_timesheet ORDER BY id DESC LIMIT 1;").split("\n")
    return datetime.datetime.fromisoformat(lines[1])


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    change((FILES / "reset.sql").read_text(encoding="utf-8"))
    snapshot()
    failed = 0
    for name, plain, fields in CASES:
        results = []
        for address in SERVERS.values():
            browser = Browser(address, "")
            browser.opener = sign_in(address, "worker", accounts["worker"])
            restore()
            # A form of the last seconds of a minute could show the next minute.
            time.sleep(max(0, 5 - time.time() % 60, (time.time() % 60 > 40) * (65 - time.time() % 60)))
            opened = datetime.datetime.now(datetime.UTC).replace(tzinfo=None)
            page = request(browser, "/en/timesheet/create", None, {})
            time.sleep(3)
            path = "/en/timesheet/create"
            answers = send(browser, {"path": path, "fields": FIELDS | fields, "plain_fields": plain}, page)
            stored = begin()
            is_opened = abs((stored - opened).total_seconds()) <= 1
            results.append((answers[0][0], "the form was opened" if is_opened else f"second {stored.second}"))
            restore()
        is_same = results[0] == results[1]
        failed += not is_same
        print("same     " if is_same else "DIFFERENT", name, *(results[:1] if is_same else results))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
