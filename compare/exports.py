#!/usr/bin/env python3
"""Compares the exported time records with those of Kimai.

    COMPARE_USERS=worker:password,lead:password,boss:password \
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 compare/exports.py [NAME ...]

Each file `NAME.sql` in `compare/exports` changes the test database, and its
first comments have the paths to compare, each one for all users. With `POST`
before it, the path is that of a form: its parameters are the fields, and the
script adds the token of the export page. The settings are made again for each
server, and the script also compares which records are exported. The script
compares the status, the headers and the body. For an XLSX file, it compares
the cells, the formulas, the formats and the sizes of the table, because
two programs write different XML for the same workbook. For a PDF file, it
compares the size of the paper and the words, also for those in a ZIP file. It
needs `pip install openpyxl`, and `pdfinfo` and `pdftotext` of poppler. Use only
a test database.
"""

import collections
import difflib
import html
import io
import os
import pathlib
import re
import subprocess
import sys
import time
import unicodedata
import xml.etree.ElementTree as ElementTree
import urllib.error
import urllib.parse
import zipfile

import openpyxl

from scenarios import FILES as SCENARIOS
from scenarios import SERVERS, Browser, change, plain, sql
from signed_in import remember_me

FILES = pathlib.Path(__file__).resolve().parent / "exports"
HEADERS = ["Content-Type", "Content-Disposition", "Content-Language", "Cache-Control",
           "Accept-Ranges", "Location"]


OPEN = {"office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0", "table": "urn:oasis:names:tc:opendocument:xmlns:table:1.0",
        "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0"}


def open_text(element) -> str:
    """The text of a paragraph of an OpenDocument file."""
    text = element.text or ""
    for part in element:
        name = part.tag.partition("}")[2]
        if name == "s":
            text += " " * int(part.get(f"{{{OPEN['text']}}}c", "1"))
        elif name in ("tab", "line-break"):
            text += "\t" if name == "tab" else "\n"
        else:
            text += open_text(part)
        text += part.tail or ""
    return text


def open_workbook(file: zipfile.ZipFile) -> list[str]:
    """An OpenDocument workbook as lines of text: its cells with a content."""
    table, office = (f"{{{OPEN[name]}}}" for name in ("table", "office"))
    lines = []
    for sheet in ElementTree.fromstring(file.read("content.xml")).iterfind(".//table:table", OPEN):
        lines.append(f"sheet {sheet.get(table + 'name')}")
        number = 0
        for row in sheet.iterfind(".//table:table-row", OPEN):
            number += int(row.get(table + "number-rows-repeated", "1"))
            column = 0
            for cell in row:
                column += int(cell.get(table + "number-columns-repeated", "1"))
                span = [cell.get(f"{table}number-{part}-spanned", "1") for part in ("columns", "rows")]
                text = "\n".join(open_text(part) for part in cell.iterfind("text:p", OPEN))
                formula = cell.get(table + "formula")
                kind = cell.get(office + "value-type")
                if formula is not None:
                    # Each program writes the name of a sheet in its own way.
                    lines.append(f"{number} {column} {span} {re.sub(r"[$' ]", "", formula)}")
                elif kind == "string" and text:
                    lines.append(f"{number} {column} {span} {text!r}")
                elif kind not in (None, "string"):
                    lines.append(f"{number} {column} {span} number {float(cell.get(office + 'value'))}")
    return lines


def workbook(body: bytes) -> list[str]:
    """The workbook as lines of text."""
    file = zipfile.ZipFile(io.BytesIO(body))
    if "content.xml" in file.namelist():
        return open_workbook(file)
    book = openpyxl.load_workbook(io.BytesIO(body))
    return [line for sheet in book.worksheets for line in cells_of(sheet)]


def cells_of(sheet) -> list[str]:
    """A sheet of a workbook as lines of text."""
    lines = [f"sheet {sheet.title}", f"filter {sheet.auto_filter.ref}",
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
                     cell.alignment.horizontal, cell.alignment.vertical or "bottom"]
            lines.append(f"{cell.coordinate} {cell.data_type} {value!r} {style}")
    return lines


def document(body: bytes) -> list[str]:
    """What a PDF file says: its title, its paper, and how often it has each word."""
    def run(*command: str) -> str:
        return subprocess.run(command, input=body, capture_output=True, check=True).stdout.decode()

    facts = dict(line.split(":", 1) for line in run("pdfinfo", "-").splitlines() if ":" in line)
    # The programs draw "fi" and some Arabic letters as one sign. One keeps the
    # sign as the text, and the other keeps only the first letter.
    text = unicodedata.normalize("NFKC", run("pdftotext", "-", "-")).replace("Rustmai", "Kimai")
    text = re.sub("f[fil]+", "f", text)
    words = collections.Counter(re.findall(r"[^\W\u0600-\u06ff\ufb50-\ufeff]+", text))
    lines = [f"{name}: {html.unescape(facts.get(name, '')).strip()}" for name in ("Title", "Page size", "Pages")]
    return lines + [f"{word} {count}" for word, count in sorted(words.items())]


def without_repeated(reference: list[str], port: list[str]) -> None:
    """Removes the words that one PDF file has more often because it has more pages.

    Two programs do not end a page at the same place. Each page has the header,
    the footer and the titles of the table again, and its own number.
    """
    start = reference.index(next(line for line in reference if line.startswith("Pages: ")))
    pages = [int(lines[start].split()[1]) for lines in (reference, port)]
    more = pages[0] - pages[1]
    if not more:
        return
    # The line that `send()` adds has no number of a word.
    words = [dict(line.rsplit(" ", 1) for line in lines[start + 1:] if not line.startswith("exported ") or "\n" not in line)
             for lines in (reference, port)]
    for word in set(words[0]) | set(words[1]):
        counts = [int(side.get(word, 0)) for side in words]
        is_number = word in {str(page) for page in range(1, max(pages) + 1)}
        is_repeated = min(counts) > 0 and (counts[0] - counts[1]) * more > 0 and (counts[0] - counts[1]) % more == 0
        if is_number or is_repeated:
            for lines, count in zip((reference, port), counts):
                if count:
                    lines.remove(f"{word} {count}")
    for lines in (reference, port):
        del lines[start]


def send(browser: Browser, path: str) -> list[str]:
    """The answer to a form, and the records that are exported after it."""
    path, _, fields = path.partition("?")
    _, _, page = browser.get("/en/export/")
    token = re.search(r'id="export-token" data-value="([^"]+)"', page)
    if token and "_token=" not in fields:
        fields += f"&_token={urllib.parse.quote_plus(token[1])}"
    answer = fetch(browser, path, fields.encode())
    return answer + ["exported " + sql("SELECT COALESCE(SUM(id * id), 0) FROM kimai2_timesheet WHERE exported = 1;")]


def fetch(browser: Browser, path: str, fields: bytes | None = None) -> list[str]:
    """The answer as lines of text."""
    try:
        answer = browser.opener.open(browser.address + path, fields)
    except urllib.error.HTTPError as error:
        answer = error
    headers = [f"{name}: {answer.headers.get(name)}" for name in HEADERS]
    headers = [line.replace(browser.address, "") for line in headers]
    # The port names its files after itself.
    headers = [re.sub("(?:kimai|rustmai)-(export|customers|projects|activities|users|invoices|contracts)", r"\1", line) for line in headers]
    headers = [re.sub(r"_\d{14}\.", "_TIME.", line) for line in headers]
    body = answer.read()
    kind = answer.headers.get("Content-Type") or ""
    if "spreadsheet" in kind:
        content = workbook(body)
    elif "pdf" in kind:
        content = document(body)
    elif "zip" in kind:
        files = zipfile.ZipFile(io.BytesIO(body))
        if "content.xml" in files.namelist():
            content = workbook(body)
        else:
            content = [f"{name}: {line}" for name in files.namelist() for line in document(files.read(name))]
    elif "csv" in kind:
        content = [repr(line) for line in body.decode().split("\n")]
    elif answer.status == 200:
        content = plain(body.decode())
    else:
        content = []
    return [f"status {answer.status}", *headers, *content]


def compare(name: str, browsers: list[Browser], path: str, settings: str) -> bool:
    """Compares one path."""
    method, _, target = path.rpartition(" ")

    def answer(browser: Browser) -> list[str]:
        if not method:
            return fetch(browser, target)
        change(settings)
        return send(browser, target)

    minute = None
    # Some files have the time on each page.
    while minute != time.localtime().tm_min:
        minute = time.localtime().tm_min
        reference, port = map(answer, browsers)
    if "Content-Type: application/pdf" in reference and "Content-Type: application/pdf" in port:
        without_repeated(reference, port)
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
            for path in re.findall(r"^-- ((?:POST )?/\S+)", text, re.MULTILINE):
                for user, cookie in cookies.items():
                    browsers = [Browser(address, cookie) for address in SERVERS.values()]
                    results.append(compare(f"{name} {user}", browsers, path, reset + text))
        finally:
            change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if results and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
