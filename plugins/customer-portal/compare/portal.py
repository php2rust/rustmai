#!/usr/bin/env python3
"""Compares the pages for a guest, who has no session, and the passwords.

    DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 plugins/customer-portal/compare/portal.py

The script needs both servers with the plugin. Clear the limits for wrong
passwords of both servers before you run it again: an address can send 10 in an
hour. Use only a test database.
"""

import pathlib
import sys
import urllib.error
import urllib.parse
import urllib.request

FOLDER = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(FOLDER.parents[2] / "compare"))

from scenarios import FILES, SERVERS, Browser, change, is_same, sql  # noqa: E402

PORTAL = "/en/auth/customer-portal/"
OLD = "/en/auth/shared-project-timesheets/"
MONTHS = ["", "?year=2026&month=3", "?year=2026&month=4&details=chart", "?year=2026&month=5", "?year=2026",
          "?month=3", "?year=2025&month=12&details=other"]
PAGES = [
    *(PORTAL + key + month for key in ("customerAll", "projectAll", "projectFirst", "projectLast", "customerTwo") for month in MONTHS),
    *(PORTAL + "customerAll" + query for query in (
        "?year=x&month=3", "?year=1900&month=3", "?year=2026&month=13", "?year=2026&month=0", "?year=2026&month=13&details=chart",
        "?year=1980&month=1", "?details[]=x")),
    PORTAL + "customerPlain?year=2026&month=3",
    PORTAL + "customerPlain?year=2026&month=4&details=chart",
    "/de/auth/customer-portal/customerAll?year=2026&month=4",
    "/ar/auth/customer-portal/customerAll?year=2026&month=3",
    "/ja/auth/customer-portal/projectAll?year=2026&month=3",
    PORTAL + "nothing", PORTAL + "unknown", PORTAL + "CUSTOMERALL?year=2026&month=3",
    PORTAL + "secretCustomer", PORTAL + "secretCustomer/p/1",
    *(PORTAL + "customerAll/p/" + project for project in (
        "1", "1?year=2026&month=3", "1?year=2026&month=4&details=chart", "2", "3", "999", "x", "1x")),
    PORTAL + "customerPlain/p/1?year=2026&month=3",
    PORTAL + "projectAll/p/1",
    OLD + "1/projectAll?year=2026&month=3", OLD + "7/projectAll?year=2026&month=3",
    OLD + "customer/1/customerAll", OLD + "customer/1/unknown", OLD + "customer/1/customerAll/project/1?year=2026&month=3",
    "/en/customer-portal", "/en/customer-portal/901/customerAll",
]


def send(browser: Browser, path: str, password: str | None) -> tuple[int, str, str]:
    """Sends a password, or asks for the page."""
    if password is None:
        return browser.get(path)
    data = urllib.parse.urlencode({"spt-password": password}).encode()
    try:
        answer = browser.opener.open(urllib.request.Request(browser.address + path, data))
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    return answer.status, target, answer.read().decode(errors="replace")


def visits() -> list[bool]:
    """The requests of guests who know the password or not."""
    customer, project = PORTAL + "secretCustomer?year=2026&month=3", PORTAL + "secretProject"
    guests: dict[str, list[Browser]] = {}
    results = []
    for guest, path, password, before in [
        ("first", customer, "", None),
        ("first", customer, "wrong", None),
        ("first", customer, "Open sesame", None),
        ("first", customer, "open sesame", None),
        ("first", customer, None, None),
        ("first", PORTAL + "secretCustomer/p/1?year=2026&month=3", None, None),
        ("first", project, None, None),
        ("first", project, "open sesame", None),
        ("first", project, "other", None),
        ("second", customer, None, None),
        ("first", customer, None, "UPDATE kimai2_customer_portals SET password = (SELECT p.password FROM"
                                  " (SELECT * FROM kimai2_customer_portals) p WHERE p.id = 907) WHERE id = 906;"),
        # The limit counts each request without access.
        *(("third", customer, f"guess {number}", None) for number in range(9)),
        ("third", customer, "other", None),
        ("third", customer, None, None),
        ("first", project, None, None),
    ]:
        if before:
            sql(before)
        if guest not in guests:
            guests[guest] = [Browser(address, "") for address in SERVERS.values()]
        answers = [send(browser, path, password) for browser in guests[guest]]
        results.append(is_same(f"{guest} guest {path} {password!r}", answers))
    return results


def main() -> int:
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset + (FOLDER / "portals.sql").read_text(encoding="utf-8"))
    try:
        results = visits()
        for path in PAGES:
            answers = [Browser(address, "").get(path) for address in SERVERS.values()]
            results.append(is_same(f"guest {path}", answers))
    finally:
        change("DELETE FROM kimai2_customer_portals;" + reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
