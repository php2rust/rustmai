"""What `ldap.py` and `saml.py` share: two servers with a settings file.

The variables: `DATABASE_SHELL` is a command that reads SQL, such as `docker
exec -i db mariadb -uroot -p... kimai`, and `KIMAI_SHELL` one that reads a shell
script inside the container of Kimai, such as `docker exec -i kimai sh`. The
port uses `DATABASE_URL` and `APP_SECRET`, as for `serve.sh`.
"""

import contextlib
import os
import shlex
import shutil
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

from sign_in import OUTPUT, PORT, ROOT

# The accounts and what the directory changes. A password has a new hash each
# time, so only its kind counts.
ROWS = """
SELECT username, email, alias, title, avatar, account, enabled, roles, auth, IF(password = '', '', LEFT(password, 7))
FROM kimai2_users ORDER BY id;
SELECT u.username, p.name, p.value FROM kimai2_user_preferences p JOIN kimai2_users u ON u.id = p.user_id
ORDER BY u.id, p.name;
"""
CONFIGURATION = "/opt/kimai/config/packages/local.yaml"


def shell(variable, text):
    command = shlex.split(os.environ[variable])
    done = subprocess.run(command, input=text, capture_output=True, text=True, check=False)
    if done.returncode:
        raise SystemExit(f"{variable}: {done.stderr or done.stdout}")
    return done.stdout


def sql(text):
    return shell("DATABASE_SHELL", text)


class Accounts:
    """Brings the accounts of the test database back to their first state."""

    TABLES = ["kimai2_users", "kimai2_user_preferences"]

    def __enter__(self):
        for table in self.TABLES:
            sql(f"DROP TABLE IF EXISTS compare_{table}; CREATE TABLE compare_{table} AS SELECT * FROM {table};")
        return self

    def reset(self, changes=""):
        users, preferences = self.TABLES
        sql(
            f"DELETE FROM {users} WHERE id NOT IN (SELECT id FROM compare_{users});"
            f"DELETE FROM {preferences}; REPLACE INTO {users} SELECT * FROM compare_{users};"
            f"DELETE FROM {preferences}; INSERT INTO {preferences} SELECT * FROM compare_{preferences};{changes}"
        )

    def __exit__(self, *_):
        self.reset()
        for table in self.TABLES:
            sql(f"DROP TABLE compare_{table};")


def wait(address):
    for _ in range(100):
        with contextlib.suppress(OSError):
            urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"{address}/en/login", timeout=20).close()
            return
        time.sleep(0.2)
    raise SystemExit(f"{address} does not answer")


@contextlib.contextmanager
def servers(settings, *, keep_counts=False):
    """Kimai and the port with this text of a settings file.

    Kimai loses the counts for its limits with its cache, so the port loses
    them too, unless `keep_counts` is true.
    """
    if not keep_counts:
        shutil.rmtree(ROOT / "compare" / "out" / "data" / "cache", ignore_errors=True)
    # The restart drops the compiled files that the web server has in memory.
    clear = "cd /opt/kimai && php bin/console cache:clear -q && chown -R www-data var/cache && apachectl graceful 2>/dev/null\n"
    shell("KIMAI_SHELL", f"cat > {CONFIGURATION} <<'SETTINGS'\n{settings}\nSETTINGS\n{clear}")
    port = None
    try:
        with tempfile.NamedTemporaryFile("w", suffix=".yaml") as file, (OUTPUT / "port.log").open("a") as log:
            file.write(settings)
            file.flush()
            command = ["sh", ROOT / "compare" / "serve.sh", PORT.rpartition(":")[2]]
            port = subprocess.Popen(command, env=os.environ | {"SETTINGS_FILE": file.name}, stdout=log, stderr=log)
            wait(PORT)
            yield
    finally:
        if port:
            port.terminate()
            port.wait()
        shell("KIMAI_SHELL", f"rm -f {CONFIGURATION}\n{clear}")


def settings_file(path, names):
    text = Path(path).read_text()
    for name, value in names.items():
        text = text.replace(name, value)
    return text
