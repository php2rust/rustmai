#!/usr/bin/env python3
"""Compares the text documents of Kimai and of the port.

    COMPARE_USERS=... DATABASE_SHELL='...' CLEAR_CACHE='...' \\
        python3 plugins/odt-templates/compare/documents.py [NAME...]

The two servers need the plugin and no other template. The script makes the
documents itself: it uploads them, makes exports and invoices with them, and
deletes them. It compares the pages, the XML of the documents in its
canonical form, and the headers. `NAME` is a part of the name of
a step; the uploads always run.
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
from xml.etree import ElementTree

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

import invoices  # noqa: E402
from exports import HEADERS  # noqa: E402
from forms import forget, restore, snapshot  # noqa: E402
from scenarios import FILES, SERVERS, change, plain  # noqa: E402

PAGE = "/en/invoice/odt-templates"
KIND = "application/vnd.oasis.opendocument.text"
NAMESPACES = " ".join(
    f'xmlns:{name}="urn:oasis:names:tc:opendocument:xmlns:{name}:1.0"' for name in ("office", "text", "table", "style")
)
EXPORT = ["date", "begin", "end", "count", "duration", "duration_decimal", "duration_minutes", "currency", "total",
          "total_nc", "total_plain", "customers", "projects", "activities", "users", "author", "unknown"]
SETTINGS = """
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id, contact, payment_terms, payment_details) VALUES
  (981, 'Text', 'Invoice', 14, 19, 'default', 'date', 'My-Invoice-v2', 'en', 3, 'Line 1\\nLine\\t2 <b>', 'Terms & more', 'CH9300762011623852957'),
  (982, 'Text for projects', 'Invoice', 14, 19, 'project', 'date', 'My-Invoice-v2', 'de', 3, NULL, NULL, 'CH9300762011623852957');
-- The plugin with the Swiss bills wants an address for each invoice.
UPDATE kimai2_customers SET name = 'Käserei  Müller', address_line1 = 'Gasse 1', address_line2 = 'Hauptstrasse 12a', postcode = '3000', city = 'Bern', country = 'CH' WHERE id = 3;
UPDATE kimai2_timesheet_meta SET visible = 0 WHERE timesheet_id = 107;
UPDATE kimai2_timesheet SET description = CONCAT('A\\tB\\r\\n\\nC ${entry.date} ', CHAR(7), '\\n') WHERE id = 109;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_rate_own_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_rate_other_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
"""


def paragraph(text: str, name: str = "p") -> str:
    return f"<text:{name}>{text}</text:{name}>"


def row(*cells: str) -> str:
    return "<table:table-row>" + "".join(f"<table:table-cell>{cell}</table:table-cell>" for cell in cells) + "</table:table-row>"


def document(kind: str = KIND, body: str | None = None) -> bytes:
    """A text document with all names and with the parts that are repeated."""
    names = [*(f"export.{name}" for name in EXPORT), *invoices.names(), "invoice.tax_rows", "entry.date"]
    span = "<text:span>{}</text:span>".format
    line = [f"{name} = ${{entry.{name}}}" for name in invoices.LINE]
    parts = [
        paragraph("Document &amp; title &#8364; ${export.projects} ${invoice.number}", "h"),
        *(paragraph(f"{name} = ${{{name}}}") for name in names if name != "entry.date"),
        # Names in more than one part.
        paragraph("$<text:s/>{export.count} " + span("$") + span("{export") + ".co" + span("unt") + "} and ${export" + span(".count} text")),
        paragraph("{${export.count}} ${} ${a b} ${export.count ${export.count} $${export.count}} <text:note><text:note-body>"
                  + paragraph("${export.count}") + "</text:note-body></text:note> ${export.co<!-- text -->unt}"),
        f"<table:table>{row(paragraph('No record'))}{row(*(paragraph(part) for part in line))}"
        f"{row(paragraph('Total ${export.duration}'))}</table:table>",
        # A table in the row, and a row in which only the inner one has a name.
        f"<table:table>{row(paragraph('${entry.date}'), f'<table:table>{row(paragraph('${entry.project}'))}</table:table>')}</table:table>",
        f"<table:table>{row(paragraph('One'), f'<table:table>{row(paragraph('${entry.project}'))}</table:table>')}</table:table>",
        f"<text:list><text:list-item>{paragraph('${entry.des' + span('cription}'))}</text:list-item><text:list-item>{paragraph('End')}</text:list-item></text:list>",
        paragraph("${entry.date} ${export.count} ${entry.meta.own} ${entry.unknown}, ${unknown}"),
    ]
    text = body or f"<office:document-content {NAMESPACES}><office:body><office:text>{''.join(parts)}</office:text></office:body></office:document-content>"
    styles = f"<office:document-styles {NAMESPACES}><style:header>{paragraph('${export.author} ${user.name}')}</style:header></office:document-styles>"
    target = io.BytesIO()
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as file:
        file.writestr("mimetype", kind, zipfile.ZIP_STORED)
        for name, content in {"content.xml": text, "styles.xml": styles, "meta.xml": "<a>${export.count}</a>"}.items():
            file.writestr(name, '<?xml version="1.0" encoding="UTF-8"?>\n' + content)
    return target.getvalue()


def lines_of(body: bytes) -> list[str]:
    """The files of a document as lines of text."""
    lines = []
    with zipfile.ZipFile(io.BytesIO(body)) as file:
        for name in file.namelist():
            text = file.read(name).decode()
            lines.append(name)
            if name.endswith(".xml"):
                # Each program writes the quotes and the empty elements in its own way.
                lines += ElementTree.canonicalize(text).replace("<text:p", "\n<text:p").split("\n")
            else:
                lines.append(text)
    return lines


def fetch(session, path: str, fields: bytes | None = None, headers: dict | None = None) -> list[str]:
    """An answer as lines of text."""
    request = urllib.request.Request(session.address + path, fields, headers or {})
    try:
        answer = session.opener.open(request)
    except urllib.error.HTTPError as error:
        answer = error
    target = (answer.headers.get("Location") or "").replace(session.address, "")
    lines = [f"status {answer.status} {target}"]
    body = answer.read()
    if answer.status in (301, 302, 303):
        return lines + fetch(session, target)
    if (answer.headers.get("Content-Type") or "") == KIND:
        kinds = [f"{name}: {answer.headers.get(name)}" for name in HEADERS]
        kinds = [re.sub("(?:kimai|rustmai)-(export|invoices)", r"\1", line) for line in kinds]
        return lines + kinds + lines_of(body)
    if answer.status != 200:
        return lines
    # The token of a link is another one for each user.
    return lines + [re.sub(r"token=[\w.%-]+", "token", line) for line in plain(body.decode())]


def upload(session, name: str, content: bytes | None, **more) -> list[str]:
    """Sends the form with a file."""
    page = session.opener.open(session.address + PAGE).read().decode()
    token = re.search(r'name="template_upload_form\[_token\]"[^>]*value="([^"]+)"', page)
    fields = {"_token": token[1] if token else "", "kind": "export", **more}
    border = uuid.uuid4().hex
    start = f'--{border}\r\nContent-Disposition: form-data; name="template_upload_form'
    parts = [f"{start}[{field}]\"\r\n\r\n{value}\r\n".encode() for field, value in fields.items() if value is not None]
    if content is not None:
        parts.append(f"{start}[document]\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n".encode() + content + b"\r\n")
    parts.append(f"--{border}--\r\n".encode())
    return fetch(session, PAGE, b"".join(parts), {"Content-Type": f"multipart/form-data; boundary={border}"})


def export_token(session) -> str:
    """The token of the form that exports records."""
    try:
        page = session.opener.open(session.address + "/en/export/").read().decode()
    except urllib.error.HTTPError:
        return ""
    token = re.search(r'id="export-token" data-value="([^"]+)"', page)
    return urllib.parse.quote_plus(token[1]) if token else ""


def delete(session, path: str) -> list[str]:
    """Opens the link of the page that deletes a template."""
    page = session.opener.open(session.address + PAGE).read().decode()
    token = re.search(r"/delete\?token=([^\"]+)", page)
    has_link = f"/{path}/delete" in page
    return [f"link {has_link}", *fetch(session, f"{PAGE}/{path}/delete?token={token[1] if token else ''}")]


def stored_invoice(session) -> list[str]:
    """Makes an invoice and downloads its document."""
    status, target = session.store(1, template=981)
    found = re.search(r"id=([0-9]+)", target)
    lines = [f"status {status} {re.sub('=[0-9]+', '', target)}"]
    if found:
        lines += fetch(session, f"/en/invoice/download/{found[1]}")
        lines.append(str(session.api("DELETE", f"/api/invoices/{found[1]}")))
        # The other server uses the same records and the same number.
        restore()
    return lines


def steps() -> dict:
    """The names of the steps, who does them, and what they do."""
    good = document()
    period = "daterange=2026-03-01+-+2026-05-31&state=3"
    uploads = {
        "page without templates": lambda s: fetch(s, PAGE),
        "upload no file": lambda s: upload(s, "", None),
        "upload without a kind": lambda s: upload(s, "a.odt", good, kind=None),
        "upload with a wrong kind": lambda s: upload(s, "a.odt", good, kind="other"),
        "upload a text": lambda s: upload(s, "a.odt", b"text"),
        "upload with another extension": lambda s: upload(s, "a.docx", good),
        "upload another kind of document": lambda s: upload(s, "a.odt", document("application/zip")),
        "upload without letters": lambda s: upload(s, "!!-_.odt", good),
        "upload a large file": lambda s: upload(s, "a.odt", good + b"0" * 2_100_000),
        "upload with a wrong token": lambda s: upload(s, "a.odt", good, _token="wrong"),
        "upload an export": lambda s: upload(s, "Uren MediaWise.odt", good),
        "upload it again": lambda s: upload(s, "Uren MediaWise.odt", good),
        "upload and replace": lambda s: upload(s, "Uren MediaWise.odt", good, replace="1"),
        "upload other letters": lambda s: upload(s, "Größe  Ærø_東京 1.0--b.ODT", document(body="<a>${entry.date} &#xe9; &lt;<![CDATA[${export.count} <]]></a>")),
        "upload a long name": lambda s: upload(s, "x" * 48 + "-yz.odt", document(body="<a>")),
        "upload a name of Kimai": lambda s: upload(s, "invoice.odt", good, kind="invoice"),
        "upload an invoice": lambda s: upload(s, "My Invoice.v2.odt", good, kind="invoice"),
    }
    exports = {
        "page with templates": lambda s: fetch(s, PAGE),
        "German page": lambda s: fetch(s, PAGE.replace("en", "de", 1)),
        "templates of invoices": lambda s: fetch(s, "/en/invoice/template"),
        "form of a template": lambda s: [line for line in fetch(s, "/en/invoice/template/981/edit") if re.search("ODT|My-Invoice", line)],
        "list of records": lambda s: fetch(s, "/en/timesheet/"),
        "export page": lambda s: fetch(s, f"/en/export/?{period}"),
        "export of the own records": lambda s: fetch(s, f"/en/timesheet/export/odt-uren-mediawise?{period}"),
        "export of the own records in no period": lambda s: fetch(s, "/en/timesheet/export/odt-uren-mediawise?daterange=&state=1&billable=2"),
        "export without a record": lambda s: fetch(s, "/en/timesheet/export/odt-uren-mediawise?daterange=2001-03-01+-+2001-05-31&state=3"),
        "export of all records": lambda s: fetch(s, f"/en/team/timesheet/export/odt-uren-mediawise?{period}"),
        "export of one project": lambda s: fetch(s, f"/en/team/timesheet/export/odt-uren-mediawise?{period}&projects%5B%5D=1&users%5B%5D=2"),
        "export of the page": lambda s: fetch(s, "/en/export/data", f"renderer=odt-uren-mediawise&{period}&exported=1&_token={export_token(s)}".encode()),
        "export with a small document": lambda s: fetch(s, f"/en/timesheet/export/odt-grosse-aero_dong-jing-1-0-b?{period}"),
        "export with a wrong document": lambda s: fetch(s, f"/en/timesheet/export/odt-{'x' * 48}?{period}"),
        "export with no document": lambda s: fetch(s, f"/en/timesheet/export/odt-no?{period}"),
    }
    bills = {
        "invoice preview": lambda s: fetch(s, f"/en/invoice/preview/1/{s.token('preview')}?{urllib.parse.urlencode({**invoices.SEARCH, 'customers[]': 1, 'template': 981})}"),
        "invoice preview for projects": lambda s: fetch(s, f"/en/invoice/preview/1/{s.token('preview')}?{urllib.parse.urlencode({**invoices.SEARCH, 'customers[]': 1, 'template': 982})}"),
        "stored invoice": stored_invoice,
        "download": lambda s: fetch(s, f"{PAGE}/export/Uren-MediaWise.odt")[:2],
        "download no template": lambda s: fetch(s, f"{PAGE}/export/no.odt"),
        "download of another kind": lambda s: fetch(s, f"{PAGE}/invoice/Uren-MediaWise.odt"),
        "delete with a wrong token": lambda s: fetch(s, f"{PAGE}/export/Uren-MediaWise.odt/delete?token=wrong"),
        "delete a used document": lambda s: delete(s, "invoice/My-Invoice-v2.odt"),
        "delete an export": lambda s: delete(s, "export/Uren-MediaWise.odt"),
    }
    others = {f"{user}: {name}": (user, step) for user in ("worker", "lead") for name, step in exports.items() if "export of" in name or "page with" in name}
    return {name: ("boss", step) for name, step in {**uploads, **exports}.items()} | others | {name: ("boss", step) for name, step in bills.items()}


def compare(name: str, step, sessions: list) -> bool:
    """Compares one step."""
    answers = [step(session) for session in sessions]
    restore()
    lines = list(difflib.unified_diff(*answers, "Kimai", "port", lineterm="", n=0))
    print("DIFFERENT" if lines else "same     ", name, answers[0][0], len(answers[0]))
    print(*(f"  {line[:300]}\n" for line in lines[: int(os.environ.get("LINES_SHOWN", "14"))]), sep="", end="")
    if os.environ.get("SHOW"):
        print(*(f"    {line[:200]}\n" for line in answers[0]), sep="", end="")
    return not lines


def clean(session) -> None:
    """Deletes the templates."""
    page = session.opener.open(session.address + PAGE).read().decode()
    for link in re.findall(r'href="([^"]*/delete\?token=[^"]+)"', page):
        fetch(session, link.replace("&amp;", "&"))


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset)
    sessions = {user: [invoices.Session(address, user, password) for address in SERVERS.values()] for user, password in accounts.items()}
    for session in sessions["boss"]:
        clean(session)
    change(reset + invoices.SETTINGS.read_text(encoding="utf-8") + SETTINGS)
    snapshot()
    results = []
    try:
        for name, (user, step) in steps().items():
            if name.startswith("upload") or not sys.argv[1:] or any(part in name for part in sys.argv[1:]):
                results.append(compare(name, step, sessions[user]))
    finally:
        forget()
        change(reset)
        for session in sessions["boss"]:
            clean(session)
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
