#!/usr/bin/env python3
"""Compares the pages for the clients, the number of their visits, the mail
about the first visit, and the links that change a report.

    COMPARE_USERS=... DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        MAIL_SERVERS=172.18.0.1:1031,127.0.0.1:1032 \
        python3 plugins/client-report/compare/share.py

The script needs both servers with the plugin, and it is their mail server, as
for `compare/mails.py`. Use only a test database.
"""

import os
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request

FOLDER = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(FOLDER.parents[2] / "compare"))

from mails import MailServer, text_of  # noqa: E402
from scenarios import FILES, SERVERS, Browser, change, is_same, sign_in, sql  # noqa: E402

BROWSER = "Mozilla/5.0 (X11; Linux x86_64) Firefox/147.0"
SETTINGS = (FILES / "reset.sql").read_text(encoding="utf-8") + (FOLDER / "share.sql").read_text(encoding="utf-8")
ROWS = ("SELECT id, views, last_view_at > NOW() - INTERVAL 1 MINUTE AS seen, revoked_at IS NULL AS works"
        " FROM kimai2_shared_reports ORDER BY id;")
# The time on the page. The two requests can be in two minutes.
NOW = re.compile(r"(?<=: )\d\d\.\d\d\.\d{4} \d\d:\d\d(?= )")
LANGUAGE = ("INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'language', '%s' FROM kimai2_users"
            " WHERE username = '%s' ON DUPLICATE KEY UPDATE value = '%s';")


def visit(browser: Browser, path: str, agent: str | None = BROWSER) -> tuple[int, str, str]:
    """Opens a page with the name of a browser, or without one."""
    headers = {} if agent is None else {"User-Agent": agent}
    if agent is None:
        browser.opener.addheaders = []
    try:
        answer = browser.opener.open(urllib.request.Request(browser.address + path, headers=headers))
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    return answer.status, target, NOW.sub("now", answer.read().decode(errors="replace"))


def pages() -> list[bool]:
    """The page of each link, one time."""
    results = []
    for token in [*(name * 32 for name in "abcdef1234"), "0" * 32, "A" * 32, "a" * 31, "x"]:
        for end in ("", "/", "/pdf/"):
            path = f"/share/{token}{end}"
            answers = [visit(Browser(address, ""), path) for address in SERVERS.values()]
            results.append(is_same(path, answers))
    return results


def visits(mails: list[MailServer]) -> list[bool]:
    """The visits that count, and the mail for the first one."""
    results = []
    first = "a" * 32
    for name, steps, before in [
        ("first visit", [(first, BROWSER)], ""),
        ("two visits", [(first, BROWSER), (first, BROWSER)], ""),
        ("a later visit", [("b" * 32, BROWSER)], ""),
        ("no name", [(first, None)], ""),
        ("blank name", [(first, " ")], ""),
        *((f"visit of {agent}", [(first, agent)], "") for agent in (
            "Slackbot-LinkExpanding 1.0", "WhatsApp/2.23", "facebookexternalhit/1.1", "SkypeUriPreview", "Mozilla Teams/1.5",
            "curl/8.5", "SomeCrawler")),
        ("no creator", [("d" * 32, BROWSER), ("1" * 32, BROWSER)], ""),
        ("creator who is not active", [("f" * 32, BROWSER)], ""),
        ("creator without an address", [(first, BROWSER)], "UPDATE kimai2_users SET email = '' WHERE id = 1;"),
        ("address that the server refuses", [(first, BROWSER)], "UPDATE kimai2_users SET email = 'refused@example.com' WHERE id = 1;"),
        ("creator with Polish", [(first, BROWSER)], LANGUAGE % ("pl", "boss", "pl")),
        ("creator with German", [(first, BROWSER)], LANGUAGE % ("de", "boss", "de")),
        ("creator in another time zone", [(first, BROWSER)],
         "UPDATE kimai2_user_preferences SET value = 'Asia/Tokyo' WHERE user_id = 1 AND name = 'timezone';"),
        ("no customer", [("2" * 32, BROWSER)], ""),
    ]:
        answers = []
        for server, address in zip(mails, SERVERS.values()):
            change(SETTINGS + before)
            server.mails.clear()
            browser = Browser(address, "")
            for token, agent in steps:
                status, target, page = visit(browser, f"/share/{token}", agent)
            time.sleep(0.2)
            written = "\n".join(text_of(mail, address) for mail in server.mails)
            answers.append((status, target, "\n".join([page, sql(ROWS), written.replace(address, "")])))
        results.append(is_same(f"{name}, {len(mails[0].mails)} mails", answers))
    return results


def changes() -> list[bool]:
    """The links of the list, with their token."""
    password = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    results = []
    for user, steps in [
        ("boss", ["901/revoke", "901/restore"]),
        ("boss", ["901/restore"]),
        ("lead", ["903/restore", "903/revoke", "909/delete", "909/delete"]),
        ("boss", ["901/revoke/wrong"]),
        ("worker", ["901/revoke/wrong"]),
    ]:
        answers = []
        for address in SERVERS.values():
            change(SETTINGS)
            browser = Browser(address, "")
            browser.opener = sign_in(address, user, password[user])
            shown = []
            for step in steps:
                token = re.search(r"/client-report/\d+/\w+/([^\"]+)\"", browser.get("/en/client-report/")[2])
                path = step if step.count("/") == 2 else f"{step}/{token[1]}"
                status, target, _ = browser.get("/en/client-report/" + path)
                shown += [f"{step} {status} {target}", sql(ROWS)]
                if status == 302:
                    shown.append(browser.get(target)[2])
            answers.append((status, target, "\n".join(shown)))
        results.append(is_same(f"{user} {' '.join(steps)}", answers))
    return results


def main() -> int:
    mails = [MailServer(address) for address in os.environ["MAIL_SERVERS"].split(",")]
    change(SETTINGS)
    try:
        results = [*pages(), *visits(mails), *changes()]
    finally:
        change("DELETE FROM kimai2_shared_reports;" + (FILES / "reset.sql").read_text(encoding="utf-8"))
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
