#!/usr/bin/env python3
"""Compares the pictures of the tasks of Kimai and of the port.

    COMPARE_USERS=... DATABASE_SHELL='...' CLEAR_CACHE='...' \\
        python3 plugins/kanban/compare/pictures.py

Each step sends a file to a task, reads it again and deletes it. The numbers
of the pictures are not compared, because the two servers use one database.
"""

import difflib
import json
import os
import pathlib
import re
import struct
import sys
import urllib.error
import urllib.request
import uuid
import zlib

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "compare"))

import invoices
from exports import HEADERS
from scenarios import FILES, SERVERS, change, sql

SETTINGS = """
DELETE FROM kimai_kanban_boards;
INSERT INTO kimai_kanban_boards (id, project_id, activity_id, title, created_at) VALUES (901, 1, 1, 'Website', '2026-01-01 10:00:00');
INSERT INTO kimai_kanban_lists (id, board_id, title, position, color) VALUES (901, 901, 'To do', 0, NULL);
INSERT INTO kimai_kanban_tasks (id, list_id, created_by_id, active_timesheet_id, title, description, position, start_date, due_date, end_date, is_done, created_at) VALUES (901, 901, 2, NULL, 'Task', NULL, 0, NULL, NULL, NULL, 0, '2026-01-01 10:00:00');
"""
STORED = "SELECT task_id, uploaded_by_id, original_name, mime_type, size, LENGTH(filename), SUBSTRING_INDEX(filename, '.', -1) FROM kimai_kanban_task_attachments ORDER BY id;"


def part(kind: bytes, content: bytes) -> bytes:
    return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))


PNG = (
    b"\x89PNG\r\n\x1a\n"
    + part(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
    + part(b"IDAT", zlib.compress(b"\0\xff\0\0"))
    + part(b"IEND", b"")
)
GIF = b"GIF89a\1\0\1\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\1\0\1\0\0\2\2D\1\0;"
JPEG = b"\xff\xd8\xff\xe0\0\x10JFIF\0\1\1\0\0\1\0\1\0\0\xff\xd9"
WEBP = b"RIFF\x1a\0\0\0WEBPVP8L\x0d\0\0\0/\0\0\0\x10\x07\x10\x11\x11\x88\x88\xfe\x07\0"
# The name of the field, the name of the file and its content.
CASES = {
    "PNG": ("file", "a.png", PNG),
    "PNG with another name": ("file", 'Ångström 100% "a"; b.JPG', PNG),
    "PNG with a path": ("file", "x/y\\z.png", PNG),
    "PNG without an extension": ("file", "picture", PNG),
    "GIF": ("file", "a.gif", GIF),
    "JPEG": ("file", "a.jpeg", JPEG),
    "WebP": ("file", "a.webp", WEBP),
    "text": ("file", "a.png", b"text"),
    "SVG": ("file", "a.svg", b'<svg xmlns="http://www.w3.org/2000/svg"/>'),
    "empty file": ("file", "a.png", b""),
    "no name": ("file", "", PNG),
    "other field": ("other", "a.png", PNG),
    "more than one file": ("file[]", "a.png", PNG),
}


def fetch(session, path: str, fields: bytes | None = None, headers: dict | None = None) -> tuple[list[str], bytes]:
    """The status and the headers of an answer, and its content."""
    request = urllib.request.Request(session.address + path, fields, headers or {})
    try:
        answer = session.opener.open(request)
    except urllib.error.HTTPError as error:
        answer = error
    kinds = [f"{name}: {answer.headers.get(name)}" for name in (*HEADERS, "Content-Length", "Accept-Ranges")]
    if answer.headers.get("Content-Type") == "application/json":
        # Kimai does not send the length of these answers.
        kinds = [line for line in kinds if not line.startswith("Content-Length")]
    if answer.status == 416:
        # Kimai gives the length of the file, but does not send it.
        return kinds[:-2], b""
    return [f"status {answer.status}", *kinds], answer.read()


def upload(session, field: str, name: str, content: bytes) -> list[str]:
    """Sends a file, reads it, reads a part of it and deletes it."""
    border = uuid.uuid4().hex
    quoted = name.replace("\\", "\\\\").replace('"', '\\"')
    start = f'--{border}\r\nContent-Disposition: form-data; name="{field}"; filename="{quoted}"\r\nContent-Type: image/x-sent\r\n\r\n'
    fields = start.encode() + content + f"\r\n--{border}--\r\n".encode()
    kind = {"Content-Type": f"multipart/form-data; boundary={border}"}
    lines, body = fetch(session, "/kanban/task/901/attachment/upload", fields, kind)
    text = body.decode()
    lines += [re.sub(r'("id":|attachment\\?/)\d+', r"\1ID", text), sql(STORED)]
    if not lines[0].endswith("200"):
        return lines
    number = json.loads(text)["id"]
    file = f"/kanban/attachment/{number}/file"
    # `bytes=900000-` is not here: the Symfony of Kimai ignores it, a newer one refuses it.
    for more in ({}, {"Range": "bytes=2-5"}, {"Range": "bytes=900000-900001"}):
        kinds, body = fetch(session, file, None, more)
        lines += [*kinds, body.hex() if len(body) < 1000 else str(len(body))]
    lines += [str(step) for step in fetch(session, f"/kanban/attachment/{number}/delete", b"")]
    lines += [sql(STORED), fetch(session, file)[0][0]]
    return lines


def main() -> int:
    accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
    reset = (FILES / "reset.sql").read_text(encoding="utf-8")
    change(reset + SETTINGS)
    sessions = [invoices.Session(address, "boss", accounts["boss"]) for address in SERVERS.values()]
    results = []
    try:
        for name, case in CASES.items():
            answers = [upload(session, *case) for session in sessions]
            lines = list(difflib.unified_diff(*answers, "Kimai", "port", lineterm="", n=0))
            print("DIFFERENT" if lines else "same     ", name, answers[0][0], len(answers[0]))
            print(*(f"  {line[:300]}\n" for line in lines[:14]), sep="", end="")
            results.append(not lines)
    finally:
        change(reset + "DELETE FROM kimai_kanban_boards;")
    print(f"{sum(results)} of {len(results)} are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
