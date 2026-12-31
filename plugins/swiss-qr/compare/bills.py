#!/usr/bin/env python3
"""Compares the invoices with a Swiss QR code of Kimai and of the port.

    COMPARE_USERS=... DATABASE_SHELL='...' CLEAR_CACHE='...' \
        python3 plugins/swiss-qr/compare/bills.py

Kimai needs the plugin, and the files `swiss-iban.html.twig` and
`qr-template.html.twig` of the plugin in its directory `var/invoices`. The
script uploads a Word document and two workbooks, which it makes itself. It
compares the pages, the texts of the documents, and the place, the size and the
pixels of the pictures. It needs `pip install openpyxl pillow`.
"""

import hashlib
import io
import json
import os
import pathlib
import re
import sys
import zipfile

import openpyxl
from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

import exports  # noqa: E402
import invoices  # noqa: E402
from forms import forget, restore, snapshot  # noqa: E402
from scenarios import FILES as SCENARIOS  # noqa: E402
from scenarios import SERVERS, change  # noqa: E402

NAME = "${invoice.swiss_qr_code_png}"
SIZED = "${invoice.swiss_qr_code_png:30mm:30mm}"


def with_text(document: bytes, part: str, old: str, new: str) -> bytes:
    """The document with another text in one of its files."""
    target = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(document)) as source, zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as file:
        for entry in source.namelist():
            content = source.read(entry)
            content = content.replace(old.encode(), new.encode()) if entry == part else content
            # The first file of an OpenDocument tells the type, so it stays plain.
            file.writestr(entry, content, zipfile.ZIP_STORED if entry == "mimetype" else zipfile.ZIP_DEFLATED)
    return target.getvalue()


def word_file(text: str) -> bytes:
    paragraph = f"<w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p>"
    return with_text(invoices.word_file(True), "word/document.xml", "<w:body>", paragraph)


def workbook_file() -> bytes:
    book = openpyxl.load_workbook(io.BytesIO(invoices.workbook_file()))
    book.active["D3"] = NAME
    target = io.BytesIO()
    book.save(target)
    # The original finds the name only in a shared text, as Excel writes it.
    shared = f'<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1"><si><t>{NAME}</t></si></sst>'
    document = with_text(target.getvalue(), "xl/worksheets/sheet1.xml", f't="inlineStr"><is><t>{NAME}</t></is>', 't="s"><v>0</v>')
    document = with_text(
        document,
        "[Content_Types].xml",
        "</Types>",
        '<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/></Types>',
    )
    document = with_text(
        document,
        "xl/_rels/workbook.xml.rels",
        "</Relationships>",
        '<Relationship Id="texts" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>',
    )
    target = io.BytesIO(document)
    with zipfile.ZipFile(target, "a", zipfile.ZIP_DEFLATED) as file:
        file.writestr("xl/sharedStrings.xml", shared)
    return target.getvalue()


DOCUMENTS = {
    "bill.docx": word_file(f"a {NAME} b"),
    "sized.docx": word_file(SIZED),
    "sheet.xlsx": workbook_file(),
    "open.ods": with_text(invoices.open_workbook_file(), "content.xml", "${testinvoice}", NAME),
}


def pixels(picture: bytes) -> str:
    """The size of a picture, and a short text for its pixels."""
    image = Image.open(io.BytesIO(picture))
    # Each program has its own kind of PNG file.
    points = image.convert("RGB").convert("L").point(lambda value: 255 if value > 127 else 0)
    return f"{image.format} {image.size} {hashlib.sha256(points.tobytes()).hexdigest()}"


def word_pictures(body: bytes) -> list[str]:
    file = zipfile.ZipFile(io.BytesIO(body))
    document = file.read("word/document.xml").decode()
    relations = file.read("word/_rels/document.xml.rels").decode() if "word/_rels/document.xml.rels" in file.namelist() else ""
    lines = [f"png {'png' in file.read('[Content_Types].xml').decode()}"]
    for style, number in re.findall(r'<v:shape[^>]*style="([^"]*)".*?<v:imagedata[^>]*r:id="([^"]*)"', document):
        relation = next(part for part in re.findall(r"<Relationship [^>]*>", relations) if f'Id="{number}"' in part)
        target = re.search(r'Target="([^"]*)"', relation)[1]
        lines.append(f"picture {style} {pixels(file.read(f'word/{target}'))}")
    return lines


def workbook_pictures(body: bytes) -> list[str]:
    file = zipfile.ZipFile(io.BytesIO(body))
    if "content.xml" in file.namelist():
        # The original writes the picture two times: PhpSpreadsheet does it, and
        # the plugin does it again, in the first cell without a text.
        sizes = [tuple(float(size) for size in found) for found in re.findall(r'<draw:frame[^>]*svg:width="([\d.]+)cm" svg:height="([\d.]+)cm"', file.read("content.xml").decode())]
        sizes += [(float(width) / 10, float(height) / 10) for width, height in re.findall(r'<draw:frame[^>]*svg:width="([\d.]+)mm" svg:height="([\d.]+)mm"', file.read("content.xml").decode())]
        names = [name for name in file.namelist() if name.startswith("Pictures/")]
        listed = [name in file.read("META-INF/manifest.xml").decode() for name in names]
        return [f"{sizes[:1]} {listed[:1]}", *(pixels(file.read(name)) for name in names[:1])]
    sheet = openpyxl.load_workbook(io.BytesIO(body)).active
    lines = []
    for picture in sheet._images:
        start, size = picture.anchor._from, picture.anchor.ext
        lines.append(f"picture {start.col} {start.row} {size.width} {size.height} {pixels(picture._data())}")
    return lines


def without_type(lines: list[str]) -> list[str]:
    """The answer without the type of an OpenDocument file: Kimai tells the type
    of an Excel file for it, and only the plugin corrects this."""
    types = ("opendocument.spreadsheet", "openxmlformats-officedocument.spreadsheetml.sheet")
    return [line for line in lines if not (line.startswith("Content-Type: ") and line.endswith(types))]


def with_pictures(read, find):
    """A function that also gives the lines for the pictures of a file."""
    return lambda body: read(body) + find(body)


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    settings = (HERE.parents[2] / "compare" / "invoices.sql").read_text(encoding="utf-8")
    change(reset + settings + (HERE / "bills.sql").read_text(encoding="utf-8"))
    snapshot()
    restore()
    invoices.word_text = with_pictures(invoices.word_text, word_pictures)
    exports.workbook = with_pictures(exports.workbook, workbook_pictures)
    sessions = [invoices.Session(address, "boss", accounts["boss"]) for address in SERVERS.values()]
    results = []
    try:
        for name, content in DOCUMENTS.items():
            for session in sessions:
                print("uploaded", name, invoices.upload(session, name, content)[0])
        for case in json.loads((HERE / "bills.json").read_text(encoding="utf-8")):
            def step(session, case=case):
                change(case.get("sql", "SELECT 1;"))
                return without_type(session.preview(1, template=case["template"]))

            results.append(invoices.compare(case["name"], step, sessions))
    finally:
        for session in sessions:
            invoices.sql("DELETE FROM kimai2_invoice_templates;")
            for name in DOCUMENTS:
                session.api("DELETE", f"/api/invoices/documents/{name.partition('.')[0]}")
        restore()
        forget()
        change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
