#!/usr/bin/env python3
"""Compares the exported time records with those of Kimai.

    COMPARE_USERS=worker:password,lead:password,boss:password \
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 compare/exports.py [NAME ...]

Each file `NAME.sql` in `compare/exports` changes the test database, and its
first comments have the paths to compare, each one for all users. The script
compares the status, the headers and the body. For an XLSX file, it compares
the cells, the formulas, the formats and the sizes of the table, because
two programs write different XML for the same workbook. It needs
`pip install openpyxl`. Use only a test database.
"""

import difflib
import io
import os
import pathlib
import re
import sys
import urllib.error

import openpyxl

from scenarios import FILES as SCENARIOS
from scenarios import SERVERS, Browser, change, plain
from signed_in import remember_me

FILES = pathlib.Path(__file__).resolve().parent / "exports"
HEADERS = ["Content-Type", "Content-Disposition", "Content-Language", "Cache-Control",
           "Accept-Ranges", "Location"]


def workbook(body: bytes) -> list[str]:
    """The workbook as lines of text."""
    book = openpyxl.load_workbook(io.BytesIO(body))
    sheet = book.active
    lines = [f"filter {sheet.auto_filter.ref}",
             f"size {sheet.max_row} {sheet.max_column}", f"frozen {sheet.freeze_panes}"]
    lines += sorted(f"merged {cells.coord}" for cells in sheet.merged_cells.ranges)
    # One entry can be for some columns, and a program can add the space around
    # the text to the width, or give it as a whole number of pixels.
    for entry in sheet.column_dimensions.values():
        lines += [f"width {number} {int(entry.width + 0.05)}" for number in range(entry.min, entry.max + 1)]
    for row in sheet.iter_rows():
        for cell in row:
            value = cell.value
            borders = [getattr(side, "style", None) for side in (cell.border.top, cell.border.bottom)]
            if value in (None, "") and not borders[0]:
                continue
            is_number = isinstance(value, (int, float)) and not isinstance(value, bool)
            value = f"{value:.9f}" if is_number else str("" if value is None else value)
            style = [cell.number_format, bool(cell.font.b), cell.font.sz, cell.font.name,
                     cell.fill.fgColor.rgb[2:] if cell.fill.fill_type else "", *borders,
                     bool(cell.alignment.shrink_to_fit), bool(cell.alignment.wrap_text),
                     cell.alignment.horizontal, cell.alignment.vertical]
            lines.append(f"{cell.coordinate} {cell.data_type} {value!r} {style}")
    return lines


def fetch(browser: Browser, path: str) -> list[str]:
    """The answer as lines of text."""
    try:
        answer = browser.opener.open(browser.address + path)
    except urllib.error.HTTPError as error:
        answer = error
    headers = [f"{name}: {answer.headers.get(name)}" for name in HEADERS]
    headers = [line.replace(browser.address, "") for line in headers]
    # The port names its files after itself.
    headers = [re.sub("(?:kimai|rustmai)-(export|customers|projects|activities|users)", r"\1", line) for line in headers]
    headers = [re.sub(r"_\d{14}\.", "_TIME.", line) for line in headers]
    body = answer.read()
    kind = answer.headers.get("Content-Type") or ""
    if "spreadsheet" in kind:
        content = workbook(body)
    elif "csv" in kind:
        content = [repr(line) for line in body.decode().split("\n")]
    elif answer.status == 200:
        content = plain(body.decode())
    else:
        content = []
    return [f"status {answer.status}", *headers, *content]


def compare(name: str, browsers: list[Browser], path: str) -> bool:
    """Compares one path."""
    reference, port = (fetch(browser, path) for browser in browsers)
    lines = list(difflib.unified_diff(reference, port, "Kimai", "port", lineterm="", n=0))
    print("DIFFERENT" if lines else "same     ", name, path, reference[0], len(reference))
    print(*(f"  {line[:300]}\n" for line in lines[:14]), sep="", end="")
    return not lines


def main() -> int:
    accounts = [account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(",")]
    cookies = {user: remember_me(user, password) for user, password in accounts}
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    results = []
    for name in sys.argv[1:] or sorted(file.stem for file in FILES.glob("*.sql")):
        text = (FILES / f"{name}.sql").read_text(encoding="utf-8")
        change(reset + text)
        try:
            for path in re.findall(r"^-- (/\S+)", text, re.MULTILINE):
                for user, cookie in cookies.items():
                    browsers = [Browser(address, cookie) for address in SERVERS.values()]
                    results.append(compare(f"{name} {user}", browsers, path))
        finally:
            change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
