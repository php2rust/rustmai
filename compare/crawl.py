#!/usr/bin/env python3
"""Follows the links of the pages and compares each page with Kimai.

The other scripts use data that was made for them. This one takes any
database, such as the demo data of Kimai or the copy of a real database, and
it sends no forms. It opens a limited number of pages of each kind, so a large
database does not take longer.

    COMPARE_USERS=name:password[:locale],... python3 compare/crawl.py [TEXT ...]

With TEXT, only the addresses with one of these texts are compared, but the
links of the other pages are followed too. `PAGES_OF_A_KIND` is the number of
pages for each kind of address (4 when it is not set). `WITHOUT` is a pattern
of addresses to leave out, such as `pdf` for a build without optimization.
`REFERENCE_URL` and `PORT_URL` are the addresses of the servers, which share
the database.
"""

import collections
import concurrent.futures
import contextlib
import html
import io
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

from scenarios import SERVERS, is_same, sign_in

LINK = re.compile(r'\b(?:href|data-href|data-url|data-event-url|data-form-url)="(/[^"#]*)')
STARTS = [
    "dashboard/",
    "timesheet/",
    "team/timesheet/",
    "quick_entry",
    "calendar/",
    "export/",
    "invoice/",
    "invoice/show",
    "invoice/template",
    "reporting/",
    "admin/customer/",
    "admin/project/",
    "admin/activity/",
    "admin/teams/",
    "admin/tags/",
    "admin/user/",
    "admin/permissions",
    "admin/system-config/",
    "profile/",
    "contract",
    "doctor",
    "about",
    "admin/plugins/",
    "help/search",
]
API_STARTS = [
    "config/colors", "config/i18n", "config/timesheet", "plugins", "users/me", "customers", "customers?visible=3",
    "projects", "projects?visible=3&order=DESC&orderBy=customer", "projects?globalActivities=1", "activities",
    "activities?visible=3&order=DESC&orderBy=id", "activities?globals=true", "users", "users?visible=3&full=true", "teams",
    "tags", "tags/find?name=a", "invoices", "timesheets", "timesheets?full=true&size=40", "timesheets?user=all&size=100",
    "timesheets?user=all&full=true&size=60&page=7", "timesheets?user=all&orderBy=rate&order=ASC&size=200",
    "timesheets?user=all&begin=2026-03-01T00:00:00&end=2026-03-31T23:59:59&size=500", "timesheets?user=all&term=alice",
    "timesheets?user=all&active=1", "timesheets/recent", "timesheets/recent?size=30", "timesheets/active",
    "timesheets?user=all&exported=0&billable=1&page=30",
]
# These addresses change data, end the session or answer with the state of the
# server, and the secret of the two-factor page is random. Of a file, only the
# type counts here: `exports.py` reads the files.
NOT_FOLLOWED = re.compile(
    r"/logout|/(?:stop|restart|duplicate|favorite|flush-log|switch-user|change-status|reload)\b"
    r"|/(?:add|remove)/|/(?:save|create)-|_switch_user|[?&](?:_token|token|setDefaultQuery|removeDefaultQuery)="
    r"|/[0-9A-Za-z_-]{10,}\.[0-9A-Za-z_-]{20,}|^/(?:build|bundles|(?:apple-)?touch-icon|favicon|manifest)|/doctor|/2fa$"
)
WITHOUT = re.compile(os.environ.get("WITHOUT") or r"(?!)")
KIND_LIMIT = int(os.environ.get("PAGES_OF_A_KIND", "4"))


def kind_of(path: str) -> str:
    """The address without its numbers and without the values of its query."""
    parts = urllib.parse.urlsplit(path)
    names = sorted({name for name, _ in urllib.parse.parse_qsl(parts.query, keep_blank_values=True)})
    return re.sub(r"\d+(?:-\d+)*", "N", parts.path) + "?" + "&".join(names)


def members_of(path: str, page: str) -> list[str]:
    """The addresses of the entities in a list of the API."""
    path = path.split("?")[0]
    try:
        items = json.loads(page)
    except ValueError:
        return []
    ids = [item["id"] for item in items if isinstance(item, dict) and "id" in item] if isinstance(items, list) else []
    links = [f"{path}/{number}" for number in ids]
    if path in {"/api/customers", "/api/projects", "/api/activities"}:
        links += [f"{link}/rates" for link in links]
    return links


def get(opener, address: str, path: str) -> tuple[int, str, str]:
    """The status, the target of a redirect, and the page or the type of a file."""
    try:
        headers = {"X-Requested-With": "Kimai"} if path.startswith("/api/") else {}
        answer = opener.open(urllib.request.Request(address + path, headers=headers), timeout=60)
    except urllib.error.HTTPError as error:
        answer = error
    except TimeoutError:
        return 0, "no answer in time", ""
    target = (answer.headers.get("Location") or "").replace(address, "")
    kind = answer.headers.get("Content-Type") or ""
    body = answer.read()
    if not kind.startswith("text/html") and "json" not in kind:
        return answer.status, target, kind
    return answer.status, target, body.decode(errors="replace").replace(address, "")


def timed(opener, address: str, path: str) -> tuple[tuple[int, str, str], float]:
    """The answer and its time in seconds."""
    start = time.perf_counter()
    answer = get(opener, address, path)
    return answer, time.perf_counter() - start


def crawl(user: str, password: str, locale: str, texts: list[str]) -> tuple[str, list[bool]]:
    """Compares the pages that one user can reach."""
    openers = [(sign_in(address, user, password), address) for address in SERVERS.values()]
    queue = collections.deque(f"/{locale}/{start}" for start in STARTS)
    queue.extend(f"/api/{start}" for start in API_STARTS)
    known = set(queue)
    count = collections.Counter()
    output, results = io.StringIO(), []
    times = []
    while queue:
        path = queue.popleft()
        answers, seconds = zip(*(timed(opener, address, path) for opener, address in openers))
        times.append((max(seconds), path, seconds))
        _, target, page = answers[0]
        if path.startswith("/api/"):
            links = members_of(path, page)
        else:
            links = [html.unescape(link) for link in LINK.findall(page)] + [target] * target.startswith("/")
            links = [link for link in links if not link.startswith("/api/")]
        for link in links:
            kind = kind_of(link)
            if link in known or NOT_FOLLOWED.search(link) or WITHOUT.search(link) or count[kind] >= KIND_LIMIT:
                continue
            count[kind] += 1
            known.add(link)
            queue.append(link)
        if texts and not any(text in path for text in texts):
            continue
        text = io.StringIO()
        with contextlib.redirect_stdout(text):
            same = is_same(f"{user} {path}", answers)
        if not same:
            # The clock can show another minute, so ask again.
            text = io.StringIO()
            answers = [get(opener, address, path) for opener, address in openers]
            with contextlib.redirect_stdout(text):
                same = is_same(f"{user} {path}", answers)
        output.write(text.getvalue())
        results.append(same)
    output.write(f"The slowest pages of {user}, in seconds for {' and '.join(SERVERS)}:\n")
    for _, path, seconds in sorted(times, reverse=True)[:5]:
        output.write(f"  {seconds[0]:.1f} {seconds[1]:.1f} {path}\n")
    return output.getvalue(), results


def main() -> int:
    accounts = [account.split(":") for account in os.environ["COMPARE_USERS"].split(",")]
    results = []
    with concurrent.futures.ProcessPoolExecutor(len(accounts)) as pool:
        jobs = [
            pool.submit(crawl, user, password, locale[0] if locale else "en", sys.argv[1:])
            for user, password, *locale in accounts
        ]
        for job in jobs:
            output, same = job.result()
            print(output, end="")
            results.extend(same)
    print(f"{results.count(True)} of {len(results)} answers are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
