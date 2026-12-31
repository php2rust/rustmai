#!/usr/bin/env python3
"""Compares the backups, and brings one back in the port.

    REFERENCE_SHELL='docker exec -i kimai sh' PORT_ROOT=/tmp/program \\
        REFERENCE_CONSOLE='docker exec -i kimai bin/console' PORT_CONSOLE=... \\
        python3 plugins/easy-backup/compare/backup.py

The other variables are those of `compare/scenarios.py`. `REFERENCE_SHELL` runs
a shell script in the container of Kimai. The port needs its data in
`PORT_ROOT/var/data`: the script writes there. `echo` is the program for the
database, so the file has the arguments that the program gets. The two
programs differ in these parts, which the script does not compare:

- The original makes, deletes and restores a backup with a GET request, and the
  port with a form that has a token.
- The original cannot restore: see `src/program.rs` and `src/restore.rs`.
- An empty line in the paths is the complete folder of the original, also with
  the backups in it. The port ignores the line.
- The rows of the status for PHP and for the plugin's own Git folder.
"""

import html
import io
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "compare"))

from scenarios import FILES, SERVERS, change, sign_in, sql  # noqa: E402

ROOT = pathlib.Path(os.environ["PORT_ROOT"])
KIMAI = "/opt/kimai/"
PAGE = "/en/admin/easy-backup"
DUMP = "/bin/echo SQL -u{user} -p{password} --host={host} --port={port} {database} --opt=\"a b\""
PATHS = "var/data/easy\r\nvar/data/easy/one.txt\nno/such/file"
OLD = [f"2020-01-0{day}_000000.zip" for day in range(1, 5)]
SETUP = """
mkdir -p var/easy_backup var/data/easy/deep/empty; echo one > var/data/easy/one.txt; echo two > "var/data/easy/deep/a b.txt"
""" + "".join(f"echo x > var/easy_backup/{name}; touch -d 2020-01-0{day + 1} var/easy_backup/{name}\n" for day, name in enumerate(OLD)) + """
echo x > var/easy_backup/other.zip
"""
CLEAN = "rm -rf var/easy_backup var/data/easy\n"
RESULTS = []


def shells(text):
    """Runs a script in the folders of both programs."""
    command = shlex.split(os.environ["REFERENCE_SHELL"])
    subprocess.run(command, input=f"cd {KIMAI}\n{text}chown -R www-data var/data var/easy_backup 2>/dev/null; true\n", text=True, check=True)
    (ROOT / "var" / "data").mkdir(parents=True, exist_ok=True)
    subprocess.run(["sh"], cwd=ROOT, input=text, text=True, check=True)


def report(name, answers, *, is_same=None):
    same = answers[0] == answers[1] if is_same is None else is_same
    RESULTS.append(same)
    print("same     " if same else "DIFFERENT", name)
    if not same:
        print(f"    Kimai: {answers[0]}\n    port:  {answers[1]}")


class Session:
    def __init__(self, address, user, is_port):
        accounts = dict(account.split(":", 1) for account in os.environ["COMPARE_USERS"].split(","))
        self.address, self.is_port = address, is_port
        self.opener = sign_in(address, user, accounts[user])

    def get(self, path, fields=None):
        data = urllib.parse.urlencode(fields).encode() if fields is not None else None
        try:
            answer = self.opener.open(self.address + path, data)
        except urllib.error.HTTPError as error:
            answer = error
        return answer.status, answer.headers, answer.read()

    def page(self):
        return self.get(f"{PAGE}/")[2].decode()

    def act(self, name, backup=""):
        """Presses a button."""
        if self.is_port:
            token = re.search(r'name="_token" value="([^"]+)"', self.page())[1]
            return self.get(f"{PAGE}/{name}", {"_token": token, "backupFilename": backup})[0]
        return self.get(f"{PAGE}/{name}?" + urllib.parse.urlencode({"backupFilename": backup}))[0]


def text(part):
    return " ".join(html.unescape(re.sub(r"<[^>]*>", " ", part)).split())


def plain(content):
    for root in (KIMAI, f"{ROOT}/"):
        content = content.replace(root, "ROOT/")
    content = re.sub(r"\[\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\]", "[TIME]", content)
    content = re.sub(r"202[1-9]-\d\d-\d\d_\d{6}", "NEW", content)
    # Two systems have two versions of `echo`.
    content = re.sub(r"\(GNU coreutils\).*", "", content).replace("NEW/'", "NEW'")
    return content.replace("Kimai", "Rustmai").replace("kimai16", "DATABASE").replace("--host=kdb", "--host=127.0.0.1")


def status(page):
    rows = re.findall(r'<th style="width:40%">(.*?)</th>\s*<td>(.*?)</td>', page, re.S)
    rows = [(plain(text(name)), "text-green" in value, plain(text(value))) for name, value in rows]
    return [row for row in rows if "PHP extension" not in row[0] and "git" not in row[0]]


def log(page):
    lines = html.unescape(re.search(r"<pre>(.*?)</pre>", page, re.S)[1])
    ignored = ("No git repository recognized", "Remove temp file", "Command failed with exit code", "No output received", "Git commit hash")
    lines = [line for line in plain(lines).splitlines() if not any(part in line for part in ignored)]
    return [line.replace("is not existing or not accessable", "does not exist") for line in lines]


def backups(page):
    """The number, the name and the size of each backup. The original has no size of its own files here."""
    return [plain(text(row)) for row in re.findall(r"<tr>\s*(<td>\d+</td>.*?</tr>)", page, re.S)]


def names(page):
    return [re.sub(r" [\d.]+MB.*", "", row) for row in backups(page)]


def flashes(page):
    decode = lambda found: chr(int(found[1], 16))  # noqa: E731
    return [re.sub(r"\\(?:u|x)([0-9A-F]{2,4})", decode, part) for part in re.findall(r"ALERT\.\w+\('(.*?)'\)", page)]


def newest(session):
    found = re.findall(r"backupFilename=(202[1-9]-[^\"&]*)", session.page())
    return sorted(found)[-1]


def content(session, name):
    """The files in a backup."""
    code, headers, body = session.get(f"{PAGE}/download?backupFilename={name}")
    with zipfile.ZipFile(io.BytesIO(body)) as archive:
        files = {item: archive.read(item).decode() for item in archive.namelist() if not item.endswith("/")}
        folders = [item for item in archive.namelist() if item.endswith("/") and "empty" in item]
    manifest = json.loads(files.pop("manifest.json"))
    manifest["software"] = plain(manifest["software"])
    manifest.pop("git")
    return code, plain(headers["Content-Disposition"]), {n: plain(t).strip() for n, t in files.items()}, folders, sorted(manifest.items())


def settings(**more):
    values = {"setting_mysqldump_command": DUMP, "setting_mysql_restore_command": "/bin/echo", "setting_paths_to_backup": PATHS} | more
    rows = ", ".join("('easy_backup.{}', '{}')".format(name, str(value).replace("\\", "\\\\").replace("'", "''")) for name, value in values.items())
    change((FILES / "reset.sql").read_text() + "DELETE FROM kimai2_configuration WHERE name LIKE 'easy_backup.%';"
           f"INSERT INTO kimai2_configuration (name, value) VALUES {rows};")


def both(sessions, work):
    return [work(session) for session in sessions]


def console(variable):
    command = os.environ[variable].replace("{uri}", "http://127.0.0.1")
    result = subprocess.run([*shlex.split(command), "EasyBackup:backup"], capture_output=True, text=True, env=os.environ | {"PLUGIN": "1"})
    return result.returncode, log(f"<pre>{html.escape(result.stdout.strip())}</pre>")


def restore(session):
    """The port brings back the files and the database."""
    name = newest(session)
    copied = ROOT / "restored.sql"
    settings(setting_mysql_restore_command=f"/usr/bin/tee {copied} < {{sql_file}}")
    changed, deleted, new = (ROOT / "var" / "data" / "easy" / file for file in ("one.txt", "deep/a b.txt", "new.txt"))
    changed.write_text("changed")
    deleted.unlink()
    new.write_text("new")
    preview = session.get(f"{PAGE}/prepareRecovery?backupFilename={name}")[2].decode()
    preview = re.findall(r"<tr>\s*<td>(.*?)</td>\s*</tr>", preview)
    report("port: the files of a backup", [["database_dump.sql", "manifest.json", "var/data/easy/deep/a b.txt", "var/data/easy/one.txt"], preview])
    session.act("restore", name)
    found = [changed.read_text(), deleted.exists() and deleted.read_text(), new.read_text()]
    report("port: the files are back", [["one\n", "two\n", "new"], found])
    report("port: the database is back", ["SQL", copied.read_text()[:3]])
    report("port: no folder stays", [[], [path.name for path in (ROOT / "var" / "easy_backup").iterdir() if path.is_dir()]])
    copied.unlink()
    settings(setting_mysql_restore_command="/bin/false")
    session.act("restore", name)
    report("port: the restore fails", [["exit status: 1"], flashes(session.page())])
    code = session.get(f"{PAGE}/delete", {"backupFilename": name})[0]
    page = session.page()
    report("port: a form without a token", [(302, True), (code, name in page)])


def main():
    shells(CLEAN)
    settings()
    sessions = [Session(address, "boss", index == 1) for index, address in enumerate(SERVERS.values())]
    try:
        report("rights", [Session(address, "lead", False).get(f"{PAGE}/")[0] for address in SERVERS.values()])
        report("status", both(sessions, lambda s: status(s.page())))
        report("no backup", both(sessions, lambda s: backups(s.page())))
        shells(SETUP)
        report("list", both(sessions, lambda s: backups(s.page())))
        report("create", both(sessions, lambda s: s.act("create_backup")))
        pages = both(sessions, Session.page)
        report("create: message", [flashes(page) for page in pages])
        report("create: log", [sorted(log(page)) for page in pages])
        report("create: list", [names(page) for page in pages])
        report("create: archive", both(sessions, lambda s: content(s, newest(s))))
        for name in ("x.zip", "../2020-01-01_000000.zip", "2020-02-01_000000.zip"):
            path = f"{PAGE}/download?" + urllib.parse.urlencode({"backupFilename": name})
            report(f"download {name}", both(sessions, lambda s, path=path: s.get(path)[0]))
        # The original has no text for the message of a wrong name.
        both(sessions, Session.page)
        restore(sessions[1])
        settings()
        report("delete", both(sessions, lambda s: s.act("delete", OLD[0])))
        report("delete: message", both(sessions, lambda s: flashes(s.page())))
        report("delete: list", both(sessions, lambda s: names(s.page())))
        settings(setting_backup_amount_max=2)
        time.sleep(1.1)
        report("console", [console("REFERENCE_CONSOLE"), console("PORT_CONSOLE")])
        report("limit: list", both(sessions, lambda s: names(s.page())))
        settings(setting_mysqldump_command="/bin/ls /no/such/file", setting_backup_amount_max=-1)
        time.sleep(1.1)
        both(sessions, lambda s: s.act("create_backup"))
        page = sessions[1].page()
        report("port: the dump fails", [(True, 2), ("No such file" in " ".join(flashes(page)), len(names(page)))])
    finally:
        shells(CLEAN)
        change((FILES / "reset.sql").read_text() + "DELETE FROM kimai2_configuration WHERE name LIKE 'easy_backup.%';")
    print(f"{RESULTS.count(True)} of {len(RESULTS)} are the same")
    return 0 if all(RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
