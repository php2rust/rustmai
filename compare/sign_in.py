#!/usr/bin/env python3
"""Compares the sign-in of the port with the sign-in of Kimai.

Both servers use the same database and the same APP_SECRET. See
compare/README.md for the preparation. The script sends the same requests to
both servers and compares the status, the headers and the body. It masks only
the values that must differ: tokens, session ids, times, the address of the
server and the name of the product.
"""

import difflib
import http.client
import json
import os
import re
import sys
from pathlib import Path
from urllib.parse import urlencode, urlsplit

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "compare" / "out"
REFERENCE = os.environ.get("REFERENCE_URL", "http://127.0.0.1:8001")
PORT = os.environ.get("PORT_URL", "http://127.0.0.1:8002")

# Headers of the web server or of a container, not of the application.
IGNORED_HEADERS = {
    "connection", "date", "keep-alive", "server", "transfer-encoding",
    "content-length", "x-powered-by", "vary",
}

# The port follows Symfony 8, and Kimai 2.78.0 uses Symfony 6.4.
VERSION_DIFFERENCES = {
    "guest / in zh-Hant-TW":
        "Symfony 8 knows the script in a language of the browser (zh_Hant_TW)",
}


class Client:
    """A browser with cookies for one server."""

    def __init__(self, base):
        self.base = base
        self.address = urlsplit(base).netloc
        self.cookies = {}
        # The address of the client, for a server that counts the failures.
        self.source = None

    def request(self, method, path, form=None, headers=None):
        connection = http.client.HTTPConnection(self.address, timeout=30, source_address=self.source)
        sent = dict(headers or {})
        if self.cookies:
            pairs = (f"{name}={value}" for name, value in self.cookies.items())
            sent["Cookie"] = "; ".join(pairs)
        body = None
        if form is not None:
            body = urlencode(form)
            sent["Content-Type"] = "application/x-www-form-urlencoded"
        connection.request(method, path, body, sent)
        response = connection.getresponse()
        content = response.read().decode("utf-8", "replace")
        received = response.getheaders()
        connection.close()
        for name, value in received:
            if name.lower() == "set-cookie":
                cookie, _, rest = value.partition(";")
                key, _, content_of_cookie = cookie.partition("=")
                if "max-age=0" in rest.lower():
                    self.cookies.pop(key, None)
                else:
                    self.cookies[key] = content_of_cookie
        return response.status, received, content

    def token(self, content):
        found = re.search(r'name="_csrf_token" value="([^"]+)"', content)
        return found.group(1) if found else ""


def mask(text, client):
    text = text.replace(client.address, "HOST")
    text = re.sub(r"(KIMAI_SESSION=)[0-9a-zA-Z,-]+", r"\1ID", text)
    text = re.sub(r"(KIMAI_REMEMBER=)(?!deleted)[^;]+", r"\1TOKEN", text)
    text = re.sub(r"(expires=)[^;]+", r"\1TIME", text, flags=re.I)
    text = re.sub(r"((?<=\s)Max-Age=)6047\d\d|604800", r"\1WEEK", text)
    text = re.sub(r'(name="_csrf_token" value=")[^"]+', r"\1TOKEN", text)
    return text


def header(name, value, client):
    name = name.lower()
    if name == "expires":
        value = "TIME"
    elif name == "content-language":
        # Symfony 8 writes de-CH where Symfony 6.4 writes de_CH.
        value = value.replace("_", "-")
    return f"{name}: {mask(value, client)}"


# The icons and the manifest in the head of a page of Kimai. The port has one
# icon of its own.
ICON_LINES = re.compile(
    r'^<(?:link (?:id="favicon" )?rel="(?:icon|apple-touch-icon|'
    r'apple-touch-icon-precomposed|manifest)"|'
    r'meta name="msapplication-config")[^>]*>\n',
    re.M,
)


# The links to the manual of Kimai tell where they are. The port sends nothing.
MANUAL = re.compile(r'\.html\?utm_source=kimai&amp;utm_medium=[\w-]+"')


# The licence wants this link on each page of the port.
SOURCE_CODE = re.compile(r'<div class="text-center mb-4"><a class="link-secondary"[^>]*>Source code</a></div>\n')


def mask_name(text):
    """The product has another name, and the port has no logo of Kimai."""
    text = SOURCE_CODE.sub("", ICON_LINES.sub("", text))
    text = re.sub(r"\b(touch-icon-192x192\.png|logo\.svg)\b", "LOGO", text)
    return re.sub(r"\b(Kimai|Rustmai)\b", "PRODUCT", text)


def view(client, answer):
    status, headers, content = answer
    kept = sorted(
        header(name, value, client)
        for name, value in headers
        if name.lower() not in IGNORED_HEADERS
    )
    lines = [f"status {status}", *kept, "", mask_name(mask(content, client))]
    return "\n".join(lines)


class Comparison:
    def __init__(self):
        self.count = 0
        self.failed = []
        OUTPUT.mkdir(parents=True, exist_ok=True)

    def check(self, name, clients, answers):
        self.count += 1
        expected, actual = (
            self.view(client, answer) for client, answer in zip(clients, answers)
        )
        if expected == actual:
            return
        self.failed.append(name)
        lines = difflib.unified_diff(
            expected.splitlines(), actual.splitlines(), "kimai", "port", lineterm="", n=1
        )
        file = re.sub(r"[^A-Za-z0-9_.-]+", "_", name) + ".diff"
        (OUTPUT / file).write_text("\n".join(lines) + "\n")

    def view(self, client, answer):
        return MANUAL.sub(".html\"", view(client, answer))

    def both(self, name, clients, method, path, forms=(None, None), headers=None):
        answers = [
            client.request(method, path, form, headers)
            for client, form in zip(clients, forms)
        ]
        self.check(name, clients, answers)
        return answers

    def report(self):
        """Prints the result and gives the exit status."""
        passed = self.count - len(self.failed)
        print(f"{passed} of {self.count} answers are the same.")
        for name in self.failed:
            reason = VERSION_DIFFERENCES.get(name)
            print(f"  different: {name}" + (f" (expected: {reason})" if reason else ""))
        return 1 if set(self.failed) - set(VERSION_DIFFERENCES) else 0


def new_clients():
    return [Client(REFERENCE), Client(PORT)]


def forms(clients, pages, user, password):
    return [
        {
            "_username": user,
            "_password": password,
            "_csrf_token": client.token(page[2]),
        }
        for client, page in zip(clients, pages)
    ]


def main():
    user, password = os.environ["COMPARE_USER"], os.environ["COMPARE_PASSWORD"]
    comparison = Comparison()
    locales = json.loads((ROOT / "config" / "locales.json").read_text())
    translated = sorted(
        name for name, settings in locales.items() if settings.get("translation")
    )

    for path in [
        "/", "/en", "/login", "/logout", "/en/", "/en/homepage", "/en/dashboard",
        "/en/login/", "/en/logout", "/en/nope", "/xx/login", "/EN/login",
        "/de_LI/login", "/en_XX/login?a=b", "/zh_Hant_TW", "/en/timesheet/",
        "/wizard/nope",
    ]:
        comparison.both(f"guest {path}", new_clients(), "GET", path)
    for language in ["de", "pt-BR,pt;q=0.8", "xx", "zh-Hant-TW", "fr;q=0.3,nl;q=0.7"]:
        comparison.both(
            f"guest / in {language}", new_clients(), "GET", "/",
            headers={"Accept-Language": language},
        )
    comparison.both(
        "guest / with own referer", new_clients(), "GET", "/",
        headers={"Referer": "http://example.com/"},
    )
    comparison.both("POST /en/login", new_clients(), "POST", "/en/login", ({}, {}))
    comparison.both(
        "login without token", new_clients(), "POST", "/en/login_check",
        ({"_username": "a", "_password": "b"},) * 2,
    )
    for locale in translated:
        comparison.both(f"login page {locale}", new_clients(), "GET", f"/{locale}/login")

    clients = new_clients()
    comparison.both("before the login", clients, "GET", "/en/dashboard")
    pages = comparison.both("login page", clients, "GET", "/en/login")
    wrong = forms(clients, pages, user, "not-the-password")
    comparison.both("wrong password", clients, "POST", "/en/login_check", wrong)
    pages = comparison.both("page after wrong password", clients, "GET", "/en/login")
    right = forms(clients, pages, user, password)
    comparison.both("right password", clients, "POST", "/en/login_check", right)
    for path in ["/", "/en/login", "/de/login", "/en/homepage", "/en/dashboard", "/en"]:
        comparison.both(f"signed in {path}", clients, "GET", path)

    # A browser that kept only the remember-me cookie.
    for client in clients:
        client.cookies.pop("KIMAI_SESSION", None)
    comparison.both("remembered", clients, "GET", "/en/homepage")
    comparison.both("logout", clients, "GET", "/en/logout")
    comparison.both("after the logout", clients, "GET", "/en/homepage")

    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
