#!/usr/bin/env python3
"""Makes invoices with Kimai and with the port.

    COMPARE_USERS=worker:password,lead:password,boss:password \
        DATABASE_SHELL='mariadb ... kimai' CLEAR_CACHE='...' \
        python3 compare/invoices.py [NAME ...]

The script uploads documents, which it makes itself. Then it opens the preview
of an invoice for each template, stores the invoice, downloads and deletes it,
and compares each answer and the rows of the database. Kimai and the port start
with the same rows. `MORE_SETTINGS` is an SQL file with other settings, such as
those of a plugin. `NAME` is a part of the name of a step. The documents have
the names of all values, so that the script compares each value. It needs
`pip install openpyxl`, and `pdfinfo` and `pdftotext` of poppler. Use only a
test database. The script deletes all uploaded documents of both servers.
"""

import difflib
import io
import os
import pathlib
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile

import openpyxl

from exports import fetch
from forms import ROWS, forget, restore, snapshot
from scenarios import FILES as SCENARIOS
from scenarios import SERVERS, change, sign_in, sql

SETTINGS = pathlib.Path(__file__).resolve().parent / "invoices.sql"
# The templates that use the parts of the example plugin.
PLUGIN = bool(os.environ.get("EXAMPLE_PLUGIN"))
PLUGIN_SETTINGS = """
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id) VALUES
  (987, 'Example', 'Invoice', 14, 19, 'example', 'example', 'example', 'de', 1), (988, 'Example Word', 'Invoice', 14, 19, 'example', 'example', 'values', 'en', 1);
"""
SEARCH = {"daterange": "2026-03-01 - 2026-04-30", "invoiceDate": "5/6/2026", "exported": "5"}
WORD = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
TYPES = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"

OWNERS = ["", ".company", ".address", ".address_line1", ".address_line2", ".address_line3", ".postcode", ".city",
          ".country", ".country_name", ".number", ".homepage", ".vat", ".vat_id", ".fax", ".phone", ".mobile",
          ".comment", ".email", ".contact", ".id", ".name", ".invoice_text", ".invoice_email", ".buyer_reference",
          ".budget_open", ".budget_open_plain", ".time_budget_open", ".time_budget_open_plain", ".meta.own"]
VALUES = {
    "invoice": ["due_date", "date", "number", "currency", "language", "currency_symbol", "vat", "tax_hide", "tax",
                "tax_nc", "tax_plain", "total_time", "duration_decimal", "first", "first_process", "last",
                "last_process", "total", "total_nc", "total_plain", "subtotal", "subtotal_nc", "subtotal_plain",
                "due_date_process", "date_process", "user"],
    "template": ["name", "company", "address", "title", "payment_terms", "contact", "vat_id", "due_days",
                 "payment_details", "country", "country_name"],
    "query": ["begin", "begin_day", "begin_month", "begin_month_number", "begin_year", "begin_process", "end",
              "end_day", "end_month", "end_month_number", "end_year", "end_process", "day", "month", "month_number",
              "year", "project", "activity"],
    "user": ["alias", "display", "email", "name", "title", "see_others", "meta.hourly_rate"],
    "project": ["", "id", "name", "comment", "order_number", "order_date", "start_date", "end_date", "number",
                "budget_open", "time_budget_open", "invoice_text", "meta.own"],
    "activity": ["", "id", "name", "comment", "number", "budget_open", "invoice_text"],
    "testify": ["unknown"],
}
LINE = ["row", "description", "description_safe", "amount", "type", "rate", "rate_nc", "rate_plain", "rate_internal",
        "rate_internal_nc", "rate_internal_plain", "total", "total_nc", "total_plain", "currency", "duration",
        "duration_format", "duration_decimal", "duration_minutes", "begin", "begin_time", "begin_timestamp", "end",
        "end_time", "end_timestamp", "date", "date_process", "week", "weekyear", "user_id", "user_name", "user_title",
        "user_alias", "user_display", "user_preference.hourly_rate", "activity", "activity_id", "project",
        "project_id", "customer", "customer_id", "category", "tags", "meta.own", "break", "break_minutes"]


def names() -> list[str]:
    """The names of all values of an invoice."""
    result = [f"{group}.{name}".rstrip(".") for group, items in VALUES.items() for name in items]
    return result + [f"{owner}{name}" for owner in ("customer", "issuer") for name in OWNERS]


def word_file(has_row: bool) -> bytes:
    """A document with all values. Some names have more than one text run."""
    def paragraph(*texts: str) -> str:
        runs = "".join(f'<w:r><w:t xml:space="preserve">{text}</w:t></w:r>' for text in texts)
        return f"<w:p>{runs}</w:p>"

    body = [paragraph(f"{name}=", "$", "{" + name[:3], name[3:] + "}", ";") for name in names()]
    cells = [f"{name}=${{entry.{name}}}" for name in LINE]
    if has_row:
        row = "".join(f"<w:tc>{paragraph(cell)}</w:tc>" for cell in ["${entry.description}", *cells])
        body.append(f"<w:tbl><w:tr><w:tc>{paragraph('Title')}</w:tc></w:tr><w:tr>{row}</w:tr></w:tbl>")
    else:
        body.append(paragraph("${testinvoice}"))
    body = "".join(body)
    target = io.BytesIO()
    kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    package = "http://schemas.openxmlformats.org/package/2006"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("[Content_Types].xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="{package}/content-types">'
                      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                      f'<Override PartName="/word/document.xml" ContentType="{TYPES}.main+xml"/></Types>')
        file.writestr("_rels/.rels", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{package}/relationships">'
                      f'<Relationship Id="rId1" Type="{kind}" Target="word/document.xml"/></Relationships>')
        file.writestr("word/document.xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{WORD}"><w:body>{body}</w:body></w:document>')
    return target.getvalue()


def workbook_file() -> bytes:
    """A workbook with all values, a row for the lines and a formula below it."""
    book = openpyxl.Workbook()
    sheet = book.active
    # Kimai looks for the row of the lines only in the first 100 rows.
    sheet.append(["Title"])
    sheet.append([f"${{entry.{name}}}" for name in LINE])
    sheet.append(["Sum", "=SUM(L2:L2)"])
    for name in names():
        sheet.append([name, f"${{{name}}}", f"a ${{{name}}} b"])
    target = io.BytesIO()
    book.save(target)
    return target.getvalue()


def open_workbook_file() -> bytes:
    """An OpenDocument workbook with all values, a row for the lines, and
    formulas below it and in another sheet."""
    names_of = {"office": "office", "table": "table", "text": "text", "style": "style", "config": "config", "meta": "meta", "number": "datastyle"}
    spaces = " ".join(f'xmlns:{name}="urn:oasis:names:tc:opendocument:xmlns:{space}:1.0"' for name, space in names_of.items())
    spaces += ' xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3"'

    def cell(*paragraphs: str, more: str = "") -> str:
        content = "".join(f"<text:p>{text}</text:p>" for text in paragraphs)
        return f'<table:table-cell office:value-type="string"{more}>{content}</table:table-cell>'

    def formula(text: str, value: str = "0") -> str:
        return f'<table:table-cell table:formula="of:={text}" office:value-type="float" office:value="{value}"><text:p>{value}</text:p></table:table-cell>'

    def row(*cells: str) -> str:
        return f"<table:table-row>{''.join(cells)}</table:table-row>"

    condition = 'IF(&quot;${entry.category}&quot;=&quot;work&quot;;&quot;${entry.activity}&quot;;&quot;&quot;)'
    rows = [row(cell("Title", more=' table:number-columns-spanned="2"'), "<table:covered-table-cell/>", cell("${invoice.<text:span>number</text:span>}")),
            '<table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="3"/></table:table-row>',
            row(*(cell(f"${{entry.{name}}}") for name in LINE), formula("[.A4]*2"), formula(condition)),
            row(cell("Sum"), formula("SUM([.L4:.L5])"), formula("[.$A$1]&amp;&quot;[.A9]&quot;"), formula("[$Other.A9]+[$'Sheet 1'.A9]")),
            row(cell("two  spaces", "and <text:s text:c=\"2\"/>${template.title} b"), cell("${testinvoice}"), cell("a", "b"))]
    rows += [row(cell(name), cell(f"${{{name}}}"), cell(f"a ${{{name}}} b")) for name in names()]
    other = row(formula("[$'Sheet 1'.A1]"), formula("SUM([$'Sheet 1'.$A$1:.$B$3])"), formula("[.A9]"), cell("${invoice.number}"))
    content = (f'<office:document-content {spaces}><office:body><office:spreadsheet><table:table table:name="Sheet 1">{"".join(rows)}</table:table>'
               f'<table:table table:name="Other">{other}</table:table></office:spreadsheet></office:body></office:document-content>')
    settings = (f'<office:document-settings {spaces}><office:settings><config:config-item-set config:name="ooo:view-settings">'
                '<config:config-item-map-indexed config:name="Views"><config:config-item-map-entry>'
                '<config:config-item config:name="ActiveTable" config:type="string">Sheet 1</config:config-item>'
                "</config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>")
    kind = "application/vnd.oasis.opendocument.spreadsheet"
    manifest = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"
    parts = {"content.xml": content, "settings.xml": settings,
             "styles.xml": f"<office:document-styles {spaces}><office:styles/></office:document-styles>",
             "meta.xml": f"<office:document-meta {spaces}><office:meta/></office:document-meta>"}
    entries = "".join(f'<manifest:file-entry manifest:full-path="{name}" manifest:media-type="{media}"/>'
                      for name, media in [("/", kind), *((name, "text/xml") for name in parts)])
    parts["META-INF/manifest.xml"] = f'<manifest:manifest xmlns:manifest="{manifest}" manifest:version="1.3">{entries}</manifest:manifest>'
    target = io.BytesIO()
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("mimetype", kind, zipfile.ZIP_STORED)
        for name, text in parts.items():
            file.writestr(name, '<?xml version="1.0" encoding="UTF-8"?>' + text)
    return target.getvalue()


def upload(browser, name: str, content: bytes) -> list[str]:
    """Sends a file with the form for the documents."""
    path = "/en/invoice/document_upload"
    page = browser.opener.open(browser.address + path).read().decode()
    token = re.search(r'name="invoice_document_upload_form\[_token\]"[^>]*value="([^"]+)"', page)
    if token is None:
        return ["no form"]
    border = uuid.uuid4().hex
    parts = [f'--{border}\r\nContent-Disposition: form-data; name="invoice_document_upload_form[_token]"\r\n\r\n{token[1]}\r\n'.encode(),
             f'--{border}\r\nContent-Disposition: form-data; name="invoice_document_upload_form[document]"; filename="{name}"\r\n'
             "Content-Type: application/octet-stream\r\n\r\n".encode() + content + b"\r\n", f"--{border}--\r\n".encode()]
    request = urllib.request.Request(browser.address + path, b"".join(parts), {"Content-Type": f"multipart/form-data; boundary={border}"})
    try:
        answer = browser.opener.open(request)
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(browser.address, "")
    lines = [f"status {answer.status} {target}"]
    page = answer.read().decode() if answer.status == 200 else browser.opener.open(browser.address + path).read().decode()
    lines += re.findall(r"ALERT\.\w+\('.*?'\)", page)
    lines += [re.sub(r"\s+", " ", text) for text in re.findall(r'(?s)invalid-feedback d-block"[^>]*>(.*?)</div>', page)]
    # The time of the last change is that of the upload.
    table = re.findall(r'(?s)<tr>\s*<td>(.*?)</td>', page)
    return lines + sorted(table)


def word_text(body: bytes) -> list[str]:
    """The text of a Word document, one line for each paragraph."""
    document = zipfile.ZipFile(io.BytesIO(body)).read("word/document.xml").decode()
    document = re.sub(r"<w:br\s*/>", "\n", document)
    return [re.sub(r"<[^>]+>", "", text) for text in re.findall(r"(?s)<w:p[ >].*?</w:p>", document)]


def get(browser, path: str, fields: bytes | None = None) -> list[str]:
    """An answer as lines of text; that for a Word document has its text."""
    try:
        answer = browser.opener.open(browser.address + path, fields)
    except urllib.error.HTTPError:
        return fetch(browser, path, fields) if fields is None else ["refused"]
    kind = answer.headers.get("Content-Type") or ""
    if "wordprocessing" in kind:
        return [kind, str(answer.headers.get("Content-Disposition")), *word_text(answer.read())]
    # PhpSpreadsheet compresses the entry with the type of an OpenDocument
    # file, so PHP does not find the type again when it reads the stored file.
    lines = fetch(browser, path, fields)
    return [line.replace(": application/vnd.oasis.opendocument.spreadsheet", ": application/zip") for line in lines]


class Session:
    """The signed-in browser of one user for one server."""

    def __init__(self, address: str, user: str, password: str):
        self.address = address
        self.opener = sign_in(address, user, password)

    def token(self, kind: str) -> str:
        """The token for the preview or for the creation of invoices."""
        search = urllib.parse.urlencode({**SEARCH, "template": 961})
        page = self.opener.open(f"{self.address}/en/invoice/?{search}").read().decode()
        found = re.search(rf'id="{kind}-token" data-value="([^"]+)"', page)
        return found[1] if found else "missing"

    def alerts(self) -> list[str]:
        """The messages of the page."""
        page = self.opener.open(f"{self.address}/en/invoice/").read().decode()
        return re.findall(r"ALERT\.\w+\('.*?'\)", page)

    def preview(self, customer: int, **search) -> list[str]:
        query = urllib.parse.urlencode({**SEARCH, "customers[]": customer, **search})
        lines = get(self, f"/en/invoice/preview/{customer}/{self.token('preview')}?{query}")
        return lines if len(lines) > 9 else lines + self.alerts()

    def number(self, pattern: str) -> list[str]:
        """The number of an invoice for the pattern of the settings."""
        change("DELETE FROM kimai2_configuration WHERE name = 'invoice.number_format';"
               f"INSERT INTO kimai2_configuration (name, value) VALUES ('invoice.number_format', '{pattern}');")
        # Kimai cannot send a file with a letter such as `Å` in its name.
        lines = self.preview(2 if "cname" in pattern else 1, template=967)
        return [lines[0], *(line for line in lines if line.startswith(("invoice.number=", "ALERT", "Content-Disp")))]

    def store(self, customer: int, **search) -> tuple[int, str]:
        """Sends the form of a customer: the status and the next page."""
        fields = {**SEARCH, "customers[]": customer, "_token": self.token("create"), **search}
        address = f"{self.address}/en/invoice/save-invoice/{customer}"
        try:
            answer = self.opener.open(address, urllib.parse.urlencode(fields).encode())
        except urllib.error.HTTPError as error:
            answer = error
        return answer.status, (answer.headers.get("Location") or "").replace(self.address, "")

    def create_twice(self, customer: int, **search) -> list[str]:
        """Stores an invoice, and then another one of the same day."""
        _, first = self.store(customer, **search)
        # The records of the first invoice are not on the second one.
        lines = self.create(customer, **{**search, "exported": "1"})
        return lines + [str(self.api("DELETE", f"/api/invoices/{first.partition('id=')[2]}"))]

    def create(self, customer: int, **search) -> list[str]:
        """Stores an invoice, and downloads and deletes it."""
        status, target = self.store(customer, **search)
        lines = [f"status {status} {target}", *sql(ROWS).splitlines(), *self.alerts()]
        found = re.search(r"id=(\d+)", target)
        if found:
            lines += get(self, f"/en/invoice/download/{found[1]}")
            path = f"/api/invoices/{found[1]}"
            lines += [f"{method} {self.api(method, path)}" for method in ("DELETE", "GET")]
        return lines

    def api(self, method: str, path: str) -> int:
        """The status of an answer of the API. Only a script sends the header."""
        headers = {"X-Requested-With": "Kimai"}
        request = urllib.request.Request(self.address + path, headers=headers, method=method)
        try:
            return self.opener.open(request).status
        except urllib.error.HTTPError as error:
            return error.code


def remove_documents(session: Session) -> None:
    """Deletes the uploaded documents that no template uses."""
    sql("DELETE FROM kimai2_invoice_templates;")
    page = session.opener.open(f"{session.address}/en/invoice/document_upload").read().decode()
    for path in set(re.findall(r'"(/api/invoices/documents/[^"]+)"', page)):
        print("deleted", path, session.api("DELETE", path))


def steps() -> dict:
    """The names of the steps and what they do."""
    word, table = word_file(True), workbook_file()
    result = {f"upload {name!r}": lambda s, name=name, content=content: upload(s, name, content) for name, content in [
        ("values.docx", word), ("Table.xlsx", table), ("open.ods", open_workbook_file()), ("no-table.ods", b"text"), ("plain.docx", word_file(False)), ("values.docx", word),
        ("a b.docx", word), ("invoice.pdf.twig", b"x"), ("x.exe", b"x"), ("averyveryverylongname1.docx", word),
        ("averyveryverylongnam.docx", word), ("no-word.docx", b"text"), ("a.b.docx", word)]}
    for template in range(961, 980):
        result[f"preview {template}"] = lambda s, template=template: s.preview(1, template=template)
    for template in (961, 962, 963, 967, 968, 973, 977):
        result[f"create {template}"] = lambda s, template=template: s.create(1, template=template)
        result[f"preview {template} in yen"] = lambda s, template=template: s.preview(2, template=template)
    result |= {f"export {path}": lambda s, path=path: get(s, path) for path in [
        "/en/invoice/export", "/de/invoice/export", "/en/invoice/export?status[]=paid&status[]=canceled",
        "/ja/invoice/export?orderBy=total_rate&order=ASC", "/en/invoice/export?searchTerm=nothing-has-this"]}
    result |= {f"number {pattern!r}": lambda s, pattern=pattern: s.number(pattern) for pattern in [
        "{Y}/{y}-{M}{m}.{D}{d}", "{YY}{yy}{MM}{DD}", "{date}-{cc}-{ccy}-{ccm}-{ccd}", "{cu,2}{cuy,3}{cum,4}{cud,1}",
        "{ustaff}+{uid}", "{c}/{cy}/{cm}/{cd}", "{cname}", "{cnumber}", "{c+1,4}", "{cy-1}", "{c+10,2}", "{unknown}", "{Y,6}",
        "text", "", "{c", "2026/001"]}
    paths = [f"/api/invoices/documents/{name}" for name in ("other", "values", "invoice", "unknown", "other")]
    result |= {
        "delete a document": lambda s: upload(s, "other.docx", word) + [f"{path} {s.api('DELETE', path)}" for path in paths],
        "preview without records": lambda s: s.preview(1, template=962, searchTerm="nothing-like-this"),
        "preview without records in Word": lambda s: s.preview(1, template=967, searchTerm="nothing-like-this"),
        "preview of a project": lambda s: s.preview(1, template=967, **{"projects[]": 1, "activities[]": 1}),
        "preview without a period": lambda s: s.preview(1, template=967, daterange=""),
        "preview without a template": lambda s: s.preview(1),
        "preview with a wrong date": lambda s: s.preview(1, template=962, invoiceDate="x"),
        "preview of an unknown customer": lambda s: s.preview(99, template=962),
        "create with a wrong token": lambda s: s.create(1, template=962, _token="x"),
        "create with an error": lambda s: s.create(1, template=962, invoiceDate="x"),
        "create without a template": lambda s: s.create(1),
        "create for a project": lambda s: s.create(1, template=962, **{"projects[]": 1}),
        "create two times": lambda s: s.create_twice(1, template=962),
        "create with a known number": lambda s: s.create(1, template=969),
    }
    if PLUGIN:
        result |= {
            "plugin: preview": lambda s: s.preview(1, template=987),
            "plugin: preview in yen": lambda s: s.preview(2, template=987),
            "plugin: create": lambda s: s.create(1, template=987),
            "plugin: create two times": lambda s: s.create_twice(1, template=987),
            "plugin: Word": lambda s: s.preview(1, template=988),
            "plugin: document": lambda s: get(s, "/en/invoice/document_download/example"),
            "plugin: delete the document": lambda s: [str(s.api("DELETE", "/api/invoices/documents/example"))],
        }
    return result


def compare(name: str, step, sessions: list[Session]) -> bool:
    """Compares one step."""
    answers = []
    for session in sessions:
        try:
            answers.append(step(session))
        finally:
            restore()
    # An unknown name in a row of a Word document has no number, and ICU4X has
    # a newer Swiss separator.
    answers = [[re.sub(r"#\d+}", "}", line).replace("&apos;", "’") for line in lines] for lines in answers]
    lines = list(difflib.unified_diff(*answers, "Kimai", "port", lineterm="", n=0))
    print("DIFFERENT" if lines else "same     ", name, answers[0][0], len(answers[0]))
    shown = int(os.environ.get("LINES_SHOWN", "14"))
    print(*(f"  {line[:300]}\n" for line in lines[:shown]), sep="", end="")
    if os.environ.get("SHOW"):
        print(*(f"    {line[:200]}\n" for line in answers[0]), sep="", end="")
    return not lines


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (SCENARIOS / "reset.sql").read_text(encoding="utf-8")
    more = pathlib.Path(os.environ["MORE_SETTINGS"]).read_text(encoding="utf-8") if "MORE_SETTINGS" in os.environ else ""
    change(reset + SETTINGS.read_text(encoding="utf-8") + (PLUGIN_SETTINGS if PLUGIN else "") + more)
    snapshot()
    restore()
    results = []
    sessions = [Session(address, "boss", accounts["boss"]) for address in SERVERS.values()]
    try:
        for name, step in steps().items():
            is_wanted = any(part in name for part in sys.argv[1:]) or not sys.argv[1:] or name.startswith("upload")
            if is_wanted:
                results.append(compare(name, step, sessions))
    finally:
        for session in sessions:
            remove_documents(session)
        restore()
        forget()
        change(reset)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
