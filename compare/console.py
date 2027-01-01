#!/usr/bin/env python3
"""Runs the console commands of Kimai and of the port.

    REFERENCE_CONSOLE='docker exec -i -e DEFAULT_URI={uri} ... php /opt/kimai/bin/console' \\
        REFERENCE_SHELL='docker exec -i ... sh -c' \\
        PORT_CONSOLE='env DEFAULT_URI={uri} target/debug/kimai-rs' \\
        MAIL_SERVERS=172.18.0.1:1031,127.0.0.1:1032 ... \\
        python3 compare/console.py [NAME ...]

The file `console.json` has a list of cases. A case has a `name`, a `command`
with its arguments, perhaps with `sql` that changes the database first and with
the `input` that a person types. The text `{directory}` in an argument stands
for an empty directory of each server. `uri` is the address of the
server in place of `{uri}` in the variables. `exit` is the exit code, if it is not 0,
and `lines` has the least number of lines that Kimai must give for a part of
the result, so that a case does not compare two empty results. The script compares the output, the exit
code, each file that the output names, the mails and the rows of the database,
and it brings the rows back after each case. `NAME` is a part of the name of a
case. A `NAME` with a slash is the path of another list without `.json`, for a
plugin; the file `.sql` next to it changes the database first. `MAIL_SERVERS` is the same as for `mails.py`: give the address to each
console as `MAILER_URL`, and a large number as `COLUMNS`. See `forms.py` for the other variables; `SHOW=1`
prints the output of Kimai. Use only a test database.
"""

import json
import os
import pathlib
import re
import shlex
import subprocess
import sys
import time

from exports import document, without_repeated, workbook
from forms import ROWS, forget, restore, snapshot
from mails import ACCOUNTS, RANDOM_ROWS, MailServer, text_of
from scenarios import FILES as SCENARIOS
from scenarios import change, differences, plain, sql

CASES = pathlib.Path(__file__).resolve().parent / "console.json"
SETTINGS = [pathlib.Path(__file__).resolve().parent / f"{name}.sql" for name in ("invoices", "console")]
# More than one of these scripts can run at a time.
DIRECTORY = f"/tmp/compare-console-{os.getpid()}"
URI = "https://time.example.com/kimai"
# Lines that are different on purpose: the log, the options that each version of Symfony has, and the commands that are
# not ported.
OWN_LINES = re.compile(r"^(\[\d{4}-|\x1b?\[?\d*m?\d{4}-\d\d-\d\dT|\d\d:\d\d:\d\d (?:CRITICAL|WARNING)|ERROR: Bad DOCTYPE)"
                       r"|^\s+(--silent|-q, --quiet|-e, --env|--no-debug|--profile)"
                       r"|^\s+kimai:(reload|reset:|translations)")
# An error in the log: of Kimai, with the values behind it, and of the port.
ERROR = re.compile(r'^\d\d:\d\d:\d\d ERROR\s+\[\w+\] (.*?)(?: \["\w+" => .*)?$|^\d{4}-\d\d-\d\dT\S+\s+ERROR\s+[\w:]+: (.*)$')
COLOUR = re.compile(r"\x1b\[\d*m")
PATH = re.compile(r"/\S+/\S+[\w)]")
# The parts of an output that are different on purpose.
OUTPUT = [
    (re.compile(r"\bIn [\w/.]+ line [\w/]+:"), "In FILE line NUMBER:"),
    (re.compile(r"rustmai(?=-export)"), "kimai"),
    (re.compile(r"Rustmai, based on Kimai"), "Kimai"),
    (re.compile(r"php /opt/kimai/bin/console|target/debug/kimai-rs"), "CONSOLE"),
    (re.compile(r"RFC (2822|5322)"), "RFC"),
    (re.compile(r"\(\d+\.\d\ds\)"), "(SECONDS)"),
    (re.compile(r"\(\d+ bytes\)"), "(SIZE)"),
    (re.compile(r"(?<=\d\d:\d\d:)\d\d(?= [+-]\d\d:\d\d)"), "SECONDS"),
    (re.compile(r"/\S*/(?=invoices/)|/tmp/compare-console-\d+(?=/)"), "/"),
    (re.compile(r"invoice_[0-9a-f]{13}"), "invoice_TIME"),
    (re.compile(r"(expires=)\d+(&hash=)[\w%.~+-]+"), r"\1TIME\2HASH"),
    # The width of a table and of a block follows the longest text.
    (re.compile(r"[ -]{2,}"), "  "),
]
# The time of a new invoice.
CREATED = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d(?=\t\S+\t[\d.]+\t[\d.]+\t[A-Z]{3}\tnew\t)")
# The language of a page: Kimai has no request in the console, and so it always writes "en".
LANGUAGE = re.compile(r'<html lang="\w+">')


class Console:
    """The console of one server."""

    def __init__(self, command: str, shell: str, mails: MailServer):
        self.command = shlex.split(command)
        self.shell = shlex.split(shell)
        self.mails = mails

    def execute(self, script: str) -> bytes:
        return subprocess.run([*self.shell, script], stdin=subprocess.DEVNULL, capture_output=True, check=False).stdout

    def content(self, path: str) -> list[str]:
        """The text of a file, which is then deleted."""
        quoted = shlex.quote(path)
        body = self.execute(f"test -f {quoted} && cat {quoted} && rm {quoted}")
        if path.endswith(".pdf"):
            return ["application/pdf", *document(body)]
        if path.endswith(".xlsx"):
            return workbook(body)
        if path.endswith(".csv"):
            return [repr(line) for line in body.decode().split("\n")]
        return plain(LANGUAGE.sub("<html>", body.decode()))

    def run(self, case: dict) -> dict[str, list[str]]:
        """What a case does."""
        self.mails.mails.clear()
        self.execute(f"rm -rf {DIRECTORY}; mkdir -m 777 {DIRECTORY}")
        arguments = [part.replace("{directory}", DIRECTORY) for part in case["command"]]
        # Without colours and without a limit of the width.
        command = [part.replace("{uri}", case.get("uri", URI)) for part in self.command]
        command += [*arguments, "--no-ansi"]
        result = subprocess.run(command, input=case.get("input", ""), capture_output=True, text=True, check=False)
        lines = [COLOUR.sub("", line) for line in (result.stdout + result.stderr).splitlines()]
        errors = [found[1] or found[2] for line in lines if (found := ERROR.match(line))]
        lines = [line for line in lines if not ERROR.match(line) and not OWN_LINES.match(line)]
        if os.environ.get("SHOW"):
            print(*lines, sep="\n")
        parts = {}
        for path in PATH.findall("\n".join(lines)):
            if path.startswith(DIRECTORY) or "/invoices/" in path:
                parts[f"file {len(parts)}"] = self.content(path)
        for pattern, replacement in OUTPUT:
            lines = [pattern.sub(replacement, line) for line in lines]
        lines = [line.strip() for line in lines if line.strip()]
        parts["output"] = [f"exit code {result.returncode}", *lines]
        parts["errors"] = errors
        parts["mails"] = [OUTPUT[1][0].sub("kimai", line) for mail in self.mails.mails for line in plain(text_of(mail, URI))]
        rows = sql(ROWS + ACCOUNTS)
        for pattern in RANDOM_ROWS:
            rows = pattern.sub("*", rows)
        rows = CREATED.sub("now", rows)
        parts["database"] = rows.splitlines()
        return parts


def compare(case: dict, consoles: list[Console]) -> bool:
    """Compares one case."""
    results: list[dict[str, list[str]]] = []
    minute = None
    # Some files have the time on each page.
    while minute != time.localtime().tm_min:
        minute = time.localtime().tm_min
        results.clear()
        for console in consoles:
            try:
                change(case.get("sql", ""))
                results.append(console.run(case))
            finally:
                restore()
    reference, port = results
    same = True
    for part in dict.fromkeys([*reference, *port]):
        one, other = reference.get(part, []), port.get(part, [])
        if one[:1] == other[:1] == ["application/pdf"]:
            without_repeated(one, other)
        if lines := differences(one, other):
            print(f"DIFFERENT {case['name']}: {part}", *[line[:300] for line in lines[:16]], sep="\n  ")
            same = False
    expected = case.get("exit", 0)
    if reference["output"][0] != f"exit code {expected}":
        print(f"UNEXPECTED {case['name']}:", *reference["output"][:8], sep="\n  ")
        same = False
    for part, count in case.get("lines", {}).items():
        if len(reference.get(part, [])) < count:
            print(f"UNEXPECTED {case['name']}: {part} of Kimai has only {len(reference.get(part, []))} lines")
            same = False
    return same


def main() -> int:
    servers = [MailServer(address) for address in os.environ["MAIL_SERVERS"].split(",")]
    consoles = [
        Console(os.environ["REFERENCE_CONSOLE"], os.environ["REFERENCE_SHELL"], servers[0]),
        Console(os.environ["PORT_CONSOLE"], "sh -c", servers[1]),
    ]
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    own = [pathlib.Path(name) for name in sys.argv[1:] if "/" in name]
    names = [name for name in sys.argv[1:] if "/" not in name]
    more = [file.with_suffix(".sql") for file in own]
    settings = [*SETTINGS, *(file for file in more if file.exists())]
    change(reset + "".join(file.read_text(encoding="utf-8") for file in settings))
    snapshot()
    restore()
    results = []
    try:
        for file in [file.with_suffix(".json") for file in own] or [CASES]:
            for case in json.loads(file.read_text(encoding="utf-8")):
                if not names or any(name in case["name"] for name in names):
                    results.append(compare(case, consoles))
    finally:
        restore()
        forget()
        change(reset)
        for console in consoles:
            console.execute(f"rm -rf {DIRECTORY}")
    print(f"{results.count(True)} of {len(results)} commands are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
