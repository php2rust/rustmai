"""Compares pages and their times with the data of a large company.

`large.sql` makes the data and has the addresses of the pages. The database
must be a scratch database with the test users: nothing removes the data.

    python3 compare/large.py --load     makes the data first
    python3 compare/large.py            only compares
    python3 compare/large.py TEXT       only the addresses with this text

The environment is that of `scenarios.py`. Each page is asked for two times,
and the second time counts.
"""

import os
import pathlib
import re
import sys
import time

from scenarios import SERVERS, Browser, is_same, sign_in, sql

DATA = pathlib.Path(__file__).resolve().parent / "large.sql"


def timed(browser: Browser, path: str) -> tuple[float, tuple[int, str, str]]:
    """The second answer, and its time in milliseconds."""
    browser.get(path)
    start = time.perf_counter()
    answer = browser.get(path)
    return (time.perf_counter() - start) * 1000, answer


def main() -> int:
    data = DATA.read_text(encoding="utf-8")
    arguments = sys.argv[1:]
    if "--load" in arguments:
        arguments.remove("--load")
        sql(data)
    paths = re.findall(r"^-- (/.*)$", data, re.MULTILINE)
    paths = [path for path in paths if all(text in path for text in arguments)]
    results = []
    for account in os.environ["COMPARE_USERS"].split(","):
        user, password = account.split(":", 1)
        browsers = []
        for address in SERVERS.values():
            browser = Browser(address, "")
            browser.opener = sign_in(address, user, password)
            browsers.append(browser)
        for path in paths:
            times, answers = zip(*(timed(browser, path) for browser in browsers))
            results.append(is_same(f"{user} {path}", list(answers)))
            print(f"  ms: {times[0]:.0f} {times[1]:.0f}", flush=True)
    print(f"{results.count(True)} of {len(results)} answers are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
