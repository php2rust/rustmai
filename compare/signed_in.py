#!/usr/bin/env python3
"""Compares the pages of signed-in users with Kimai, through rust-anything.

    COMPARE_USERS=name:password,... python3 compare/signed_in.py [PATH ...]

It signs in each user at the reference and puts the remember-me cookie in the
requests, because rust-anything carries no cookie from answer to answer. Kimai
and the port accept each other's cookies when their `APP_SECRET` is the same.
"""

import http.cookiejar
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import threading
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "compare/out/signed-in"
REFERENCE_PORT = int(os.environ.get("REFERENCE_PORT", "8001"))
TOOL = os.environ.get("RUST_ANYTHING", "rust-anything")
COOKIE = "KIMAI_REMEMBER"
PATHS = [
    "/",
    "/en/",
    "/en/about",
    "/de/about",
    "/ar/about",
    "/ja/about",
    "/zh_Hant/about",
    "/en/no-such-page",
    "/en/timesheet/",
    "/de/timesheet/page/2",
    "/en/timesheet/?searchTerm=line&size=10&orderBy=duration&order=ASC",
    "/en/timesheet/?customers%5B%5D=1&projects%5B%5D=1&state=3&billable=1",
    "/en/timesheet/?daterange=2026-03-01+-+2026-03-31&tags%5B%5D=2",
    "/en/timesheet/?daterange=nonsense&size=11",
    "/en/timesheet/create?from=2026-03-01T08:07:00&to=2026-03-01T09:11:00",
    "/de/timesheet/create?customer=1&project=2&begin=2026-03-01&end=2026-03-01",
    "/en/timesheet/1/edit",
    "/en/timesheet/2/edit",
    "/en/timesheet/2/duplicate",
    "/en/timesheet/5/edit",
    "/en/timesheet/99999/edit",
]

# What differs on purpose or with the time; everything else must be the same.
NORMALIZERS = {
    # Kimai asks its shop for a list of PHP plugins, which the port does not do.
    "shop": r"""<script type="text/javascript">[^<]*plugin\\u0020information[^<]*</script>""",
    # The port has no `browserconfig.xml`, which old Windows versions read.
    "application-name": r'<meta name="application-name"[^>]*>(?:\s*<meta name="msapplication-config"[^>]*>)?',
    "product": r"Kimai|Rustmai",
    # The port cannot use an OpenDocument file.
    "port": r"127\.0\.0\.1:\d+",
    # Symfony 8 writes the `Content-Language` header with a hyphen.
    "language": r"^zh[_-]Hant$",
    # The number for the browser changes when a file of a plugin changes.
    "file": r"(?<=[?;]v=)\d+(?=\")",
    # A calendar file has the time now.
    "event-time": r"(?:DTSTAMP|SEQUENCE):\d{8}\w*",
    "clock": r"\d\d:\d\d:\d\d GMT",
    "remember": COOKIE + r"=[^;]+; expires=[^;]+; Max-Age=\d+",
    "session": r"KIMAI_SESSION=[0-9a-f]+",
    "token": r"[0-9a-f]+\.[\w-]{20,}\.[\w-]{20,}",
    # The same in a script, where a hyphen is a code.
    "script-token": r"(?<=Token = ')[^']*",
    # The time now where a customer is.
    "customer-time": r"[^<>]{0,99} \([A-Z]\w+/[\w/]+\)</td>",
    # The port has newer data than Kimai for the examples of these locales
    # (ICU 78 and ICU 76): the place of the euro, the kind of the space and of
    # the apostrophe in an amount, and the names of the halves of a day.
    "locale-example": r"(?:Deutsch \((?:Schweiz|Liechtenstein)|English \((?:Czechia|Georgia|Hungary|Norway|Poland|Romania|Switzerland|Ukraine)"
    r"|Español \([^)]+|Français \(Suisse|Italiano \(Svizzera|Português \(Macau, RAE da China|Esperanto|ਪੰਜਾਬੀ)\)? – [^<]*",
    # The list of the locales has the time now, and numbers from the same data.
    "locale-cell": r"(?:col_time|col_decimal|col_money)\">\s*[^<\s][^<]*</td>",
    # The time of a running record moves on between two requests.
    "running": r'(data-since="[^"]*"(?:\s+class="duration ")?>)-?\d+:\d\d',
    # The calendar gives the time now to its script.
    "now": r"(now: '\d{4}-\d\d-\d\dT)\d\d:\d\d:\d\d",
    # The id of a chart is the time.
    "chart": r"DailyWorkingTimeChart_[0-9a-f]+",
    # The port does not tell the manual where the visitor comes from.
    "manual": r"\.html(?:\?utm_source=kimai&amp;utm_medium=[\w-]+)?\"",
    # Symfony 8 connects a field with its error for screen readers.
    "field-error": r'<(?:input|select|textarea)[^>]*is-invalid[^>]*>|<div class="invalid-feedback d-block"[^>]*>',
    "field-group": r' aria-(?:describedby="(?:\w+_error\d+ ?)+"|invalid="true")| \w+_error\d+\b',
    # Symfony 8 hides the empty option of a required select box.
    "placeholder": r'<option value=""(?: hidden="hidden")?',
    "collapse": r"(?:collapse|accordion)_[0-9a-f]+",
    # The port has an icon of its own.
    "icons": r'(?:\s*<link (?:id="favicon" )?rel="(?:icon|apple-touch-icon(?:-precomposed)?|manifest)"[^>]*>)+',
    "logo": r"/touch-icon-\d+x\d+\.png|/logo\.svg",
    # The port has its own text about its origin.
    "about": r'(?s)<div class="card-body card_intro.*?card_license',
    "source": r'(?s)\s*<li class="list-inline-item">\s*<a class="link-secondary" href="[^"]*" target="_blank">Source code</a>\s*</li>',
    # The pages before the sign-in have the same link.
    "source_before_sign_in": r'\s*<div class="text-center mb-4">\s*<a class="link-secondary" href="[^"]*" target="_blank">\s*Source code</a>\s*</div>',
}


def remember_me(user: str, password: str) -> str:
    """Signs in and returns the value of the remember-me cookie."""
    jar = http.cookiejar.CookieJar()
    opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(jar)
    )
    base = f"http://127.0.0.1:{REFERENCE_PORT}/en/"
    page = opener.open(base + "login").read().decode()
    token = re.search(r'name="_csrf_token"[^>]*value="([^"]+)"', page)
    if token is None:
        sys.exit("the sign-in page has no token")
    form = {"_username": user, "_password": password, "_csrf_token": token[1]}
    try:
        opener.open(base + "login_check", urllib.parse.urlencode(form).encode())
    except urllib.error.HTTPError:
        pass  # The page after the sign-in is not important.
    for cookie in jar:
        if cookie.name == COOKIE:
            return cookie.value or ""
    sys.exit(f"{user} cannot sign in")


def relay(port: int) -> None:
    """Passes connections to the reference, which has a fixed port.

    It removes the `Vary` header that Apache, and not Kimai, adds.
    """

    def pipe(source: socket.socket, target: socket.socket) -> None:
        try:
            while data := source.recv(65536):
                target.sendall(data.replace(b"Vary: Accept-Encoding\r\n", b""))
            target.shutdown(socket.SHUT_WR)
        except OSError:
            pass

    with socket.create_server(("127.0.0.1", port), backlog=64) as server:
        while True:
            client, _ = server.accept()
            upstream = socket.create_connection(("127.0.0.1", REFERENCE_PORT))
            for ends in ((client, upstream), (upstream, client)):
                threading.Thread(target=pipe, args=ends, daemon=True).start()


def write_inputs(path: pathlib.Path, paths: list[str]) -> None:
    """Writes one request for each user and path."""
    lines = []
    for account in os.environ["COMPARE_USERS"].split(","):
        user, password = account.split(":", 1)
        cookie = f"{COOKIE}={remember_me(user, password)}"
        for number, url in enumerate(paths):
            name = re.sub(r"[^a-z0-9]+", "-", f"{user}-{number:02}{url}".lower())
            headers = {"Cookie": cookie, "Accept-Language": "en"}
            lines.append(json.dumps({"name": name.strip("-"), "path": url, "headers": headers}))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    if sys.argv[1:2] == ["--relay"]:
        relay(int(sys.argv[2]))
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    inputs = OUT / "inputs.jsonl"
    write_inputs(inputs, sys.argv[1:] or PATHS)
    normalize = [f"--normalize={name}={regex}" for name, regex in NORMALIZERS.items()]
    script = pathlib.Path(__file__).resolve()
    subprocess.run(
        [TOOL, "app", "record", str(OUT), "--http", "--no-traps", "--inputs", str(inputs)]
        + ["--ready", "GET /en/login", *normalize]
        + ["--", sys.executable, str(script), "--relay", "{port}"],
        check=True,
    )
    build = os.environ.get("PORT_COMMAND", str(ROOT / "compare/serve.sh") + " {port}")
    return subprocess.run([TOOL, "app", "replay", str(OUT), "--build", build]).returncode


if __name__ == "__main__":
    sys.exit(main())
