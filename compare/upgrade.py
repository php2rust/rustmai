#!/usr/bin/env python3
"""Updates databases of older versions with Kimai and with the port.

    DATABASE_URL='mysql://root:...@172.18.0.2:3306/{name}?charset=utf8mb4&serverVersion=11.4.0-MariaDB' \\
        CLIENT='docker exec -i ... mariadb ...' DUMP='docker exec ... mariadb-dump ...' \\
        REFERENCE_CONSOLE='docker exec -e DATABASE_URL={url} ... php /opt/kimai/bin/console' \\
        PORT_CONSOLE='env DATABASE_URL={url} target/debug/kimai-rs' \\
        python3 compare/upgrade.py [NAME ...]

Kimai makes a database with the tables of an older version, and the script puts
the rows of the files in `compare/upgrade` in it. Then Kimai updates one copy
and the port another one. The script compares the definition of each table and
all rows. It makes the databases `compare_reference` and `compare_port` new,
and deletes them at the end.
"""

import os
import pathlib
import re
import shlex
import subprocess
import sys

from scenarios import differences

FILES = pathlib.Path(__file__).resolve().parent / "upgrade"
# The version before the update, and the files with the rows.
CASES = {
    "nothing": (None, []),
    "no rows": ("20200205115243", []),
    "early": ("20200205115243", ["early"]),
    "early with the versions of Doctrine 1": ("20200205115243", ["early", "versions_1"]),
    "early with the versions of Doctrine 2": ("20200205115243", ["early", "versions_2"]),
    "early with an unknown version": ("20200205115243", ["early", "unknown"]),
    "late": ("20260802173206", ["late"]),
    "late without rows": ("20260802173206", []),
    "newest": ("latest", ["versions_2"]),
}
NAMES = ["compare_reference", "compare_port"]
# When a migration ran, and what the server knows about the next id.
TIME = re.compile(r"(?<=\\Version)(\d{14}'),('[^']+'|NULL),(\d+|NULL)\)")
NEXT_ID = re.compile(r" AUTO_INCREMENT=\d+")
# MySQL writes this for a table that comes from a dump.
CHARACTER_SET = re.compile(r"(?<=\)) CHARACTER SET utf8mb[34](?= COLLATE)|(?<=text) CHARACTER SET utf8mb[34](?= COLLATE)")


def execute(command: str, text: str = "", **values: str) -> subprocess.CompletedProcess:
    parts = [part.format(**values) if values else part for part in shlex.split(command)]
    return subprocess.run(parts, input=text, capture_output=True, text=True, check=False)


def query(text: str, name: str = "") -> None:
    result = execute(f"{os.environ['CLIENT']} {name}", text)
    if result.returncode:
        sys.exit(f"The database reports: {result.stderr}")


def console(server: str, name: str, *arguments: str) -> subprocess.CompletedProcess:
    command = os.environ[f"{server}_CONSOLE"] + " " + shlex.join([*arguments, "--no-ansi", "-n"])
    return execute(command, url=os.environ["DATABASE_URL"].replace("{name}", name))


def dump(name: str) -> str:
    return execute(f"{os.environ['DUMP']} --skip-comments --skip-extended-insert --complete-insert=0 --hex-blob {name}").stdout


def compare(title: str) -> bool:
    """Compares one case."""
    version, files = CASES[title]
    for name in NAMES:
        query(f"DROP DATABASE IF EXISTS {name}; CREATE DATABASE {name} DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;")
    if version:
        target = version if version == "latest" else rf"DoctrineMigrations\Version{version}"
        result = console("REFERENCE", NAMES[0], "doctrine:migrations:migrate", target)
        if result.returncode:
            sys.exit(f"Kimai cannot make the old database: {result.stderr[-500:]}")
        query("".join((FILES / f"{file}.sql").read_text(encoding="utf-8") for file in files), NAMES[0])
        query(dump(NAMES[0]), NAMES[1])
    codes = [console("REFERENCE", NAMES[0], "doctrine:migrations:migrate", "--allow-no-migration").returncode]
    result = console("PORT", NAMES[1], "kimai:update")
    codes.append(result.returncode)
    if os.environ.get("SHOW"):
        print(result.stdout, result.stderr)
    tables = [CHARACTER_SET.sub("", NEXT_ID.sub("", TIME.sub(r"\1)", dump(name)))).splitlines() for name in NAMES]
    lines = differences(*tables)
    if codes != [0, 0]:
        lines.insert(0, f"exit codes {codes}: {result.stderr[-300:]}")
    print("DIFFERENT" if lines else "same     ", title, f"({len(tables[0])} lines)")
    print(*(f"  {line[:300]}\n" for line in lines[:16]), sep="", end="")
    return not lines


def main() -> int:
    try:
        results = [compare(title) for title in sys.argv[1:] or CASES]
    finally:
        query("".join(f"DROP DATABASE IF EXISTS {name};" for name in NAMES))
    print(f"{results.count(True)} of {len(results)} databases are the same")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
