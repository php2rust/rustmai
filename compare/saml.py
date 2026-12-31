#!/usr/bin/env python3
"""Compares the sign-in with SAML. Usage: python3 compare/saml.py [FILE ...]

It needs the users `worker` and `boss` (see README.md) and the variables of
`external.py`. The script is the identity provider: `saml/idp.php` makes new
keys in the container of Kimai, and signs and encrypts the messages with the
library of Kimai. For each settings file in `saml/`, both servers get the same
messages, and the script compares the answers and the accounts in the database.
"""

import base64
import json
import os
import re
import sys
import time
import zlib
from pathlib import Path
from urllib.parse import parse_qsl, quote, quote_plus, urlencode, urlsplit
from uuid import uuid4

from external import ROWS, Accounts, servers, settings_file, shell, sql
from sign_in import Comparison, new_clients

FILES = Path(__file__).resolve().parent / "saml"
SITE = "https://time.example.com/auth/saml"
IDP = "https://idp.example.com/entity?id=1"
RSA = "http://www.w3.org/2001/04/xmldsig-more#rsa-"
SHA1 = "http://www.w3.org/2000/09/xmldsig#"
XENC = "http://www.w3.org/2001/04/xmlenc#"
SUCCESS = "urn:oasis:names:tc:SAML:2.0:status:Success"
INCLUSIVE = "http://www.w3.org/TR/2001/REC-xml-c14n-20010315"
SIGN = {"sign": "Assertion"}
SIGN_RESPONSE = {"sign": "Response"}
ENCRYPT = {"encrypt": "Assertion"}
ENCRYPT_NAME = {"encrypt": "NameID"}


def idp(task, **values):
    text = json.dumps({"task": task, **values})
    code = "\n".join((FILES / "idp.php").read_text().splitlines()[1:])
    script = f"cat > /tmp/idp.php <<'CODE'\n<?php\n{code}\nCODE\nphp /tmp/idp.php <<'TASK'\n{text}\nTASK\n"
    return json.loads(shell("KIMAI_SHELL", script))


def moment(seconds):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + seconds))


def attribute(name, *values, friendly=""):
    texts = "".join(f"<saml:AttributeValue>{value}</saml:AttributeValue>" for value in values)
    return f'<saml:Attribute Name="{name}"{friendly}>{texts}</saml:Attribute>'


ATTRIBUTES = {
    "Email": ["ada@example.com"], "FirstName": ["Ada"], "LastName": ["Lovelace"], "Login": ["ada"],
    "Roles": ["Admins", "Other"], "Password": ["secret"], "Avatar": ["https://example.com/a.png"],
}


def response(user="ada", name=None, issuer=IDP, assertion_issuer=IDP, destination=f"{SITE}/acs", recipient=f"{SITE}/acs",
             audience=f"{SITE}/metadata", status=None, start=-60, end=300, confirmation_end=300, session_end=3600,
             extra="", more="", attributes=None, root="", version="2.0", session=' SessionIndex="_session"',
             statement=None, conditions=None, method="bearer"):
    """A message for a user. Each argument changes one part."""
    values = ATTRIBUTES | {"Login": [user]} | (attributes or {})
    texts = "".join(attribute(key, *found) for key, found in values.items() if found is not None)
    if name is None:
        name = f'<saml:NameID Format="urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified">{user}</saml:NameID>'
    if status is None:
        status = f'<samlp:Status><samlp:StatusCode Value="{SUCCESS}"/></samlp:Status>'
    if statement is None:
        statement = (
            f'<saml:AuthnStatement AuthnInstant="{moment(-60)}" SessionNotOnOrAfter="{moment(session_end)}"{session}>'
            "<saml:AuthnContext><saml:AuthnContextClassRef>urn:oasis:names:tc:SAML:2.0:ac:classes:Password"
            "</saml:AuthnContextClassRef></saml:AuthnContext></saml:AuthnStatement>")
    if conditions is None:
        restriction = f"<saml:AudienceRestriction><saml:Audience>{audience}</saml:Audience></saml:AudienceRestriction>" if audience else ""
        conditions = f'<saml:Conditions NotBefore="{moment(start)}" NotOnOrAfter="{moment(end)}">{restriction}</saml:Conditions>'
    to = f' Destination="{destination}"' if destination is not None else ""
    by = f"<saml:Issuer>{issuer}</saml:Issuer>" if issuer is not None else ""
    return (
        '<?xml version="1.0"?>\n'
        '<samlp:Response xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"'
        f' ID="_r{uuid4().hex}" Version="{version}" IssueInstant="{moment(0)}"{to}{root}>{by}{status}'
        f'<saml:Assertion xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" ID="_a{uuid4().hex}" Version="2.0" IssueInstant="{moment(0)}">'
        f"<saml:Issuer>{assertion_issuer}</saml:Issuer><saml:Subject>{name}"
        f'<saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:{method}">'
        f'<saml:SubjectConfirmationData NotOnOrAfter="{moment(confirmation_end)}" Recipient="{recipient}"/></saml:SubjectConfirmation></saml:Subject>'
        f"{conditions}{statement}<saml:AttributeStatement>{texts}{extra}</saml:AttributeStatement></saml:Assertion>{more}</samlp:Response>")


def failure(code, more=""):
    return f'<samlp:Status><samlp:StatusCode Value="urn:oasis:names:tc:SAML:2.0:status:{code}">{more}</samlp:StatusCode>'


EVIL = '<saml:Assertion ID="_evil" Version="2.0" IssueInstant="2026-01-01T00:00:00Z"><saml:Issuer>x</saml:Issuer></saml:Assertion>'
QUALIFIER = '<saml:NameID SPNameQualifier="{}">ada</saml:NameID>'

# The arguments of `response()`, the steps of the identity provider and the
# change of the database.
CASES = {
    "plain": {
        "new user": ({}, [SIGN]),
        "signed response": ({}, [SIGN_RESPONSE]),
        "both signed": ({}, [SIGN, SIGN_RESPONSE]),
        "stored user": ({"user": "worker", "attributes": {"Roles": ["Management"], "Email": ["worker@example.com"]}}, [SIGN]),
        "name in capitals": ({"user": "WORKER"}, [SIGN]),
        "mail address of a user": ({"user": "worker@example.com"}, [SIGN]),
        "other letters": ({"user": "wörker"}, [SIGN]),
        "administrator without a role": ({"user": "boss", "attributes": {"Roles": ["Other"]}}, [SIGN]),
        "no roles": ({"user": "boss", "attributes": {"Roles": None}}, [SIGN]),
        "disabled": ({"user": "worker"}, [SIGN], "UPDATE kimai2_users SET enabled = 0 WHERE username = 'worker';"),
        "stored user of SAML": ({"user": "worker"}, [SIGN], "UPDATE kimai2_users SET auth = 'saml' WHERE username = 'worker';"),
        "stored user of LDAP": ({"user": "worker"}, [SIGN], "UPDATE kimai2_users SET auth = 'ldap' WHERE username = 'worker';"),
        "title": ({"attributes": {"Title": ["Countess &amp; &lt;b&gt;", "Other"]}}, [SIGN]),
        "missing attribute": ({"attributes": {"LastName": None}}, [SIGN]),
        "attribute without a value": ({"attributes": {"LastName": []}}, [SIGN]),
        "wrong mail address": ({"user": "worker", "attributes": {"Email": ["wrong"]}}, [SIGN]),
        "new user, wrong mail address": ({"attributes": {"Email": ["wrong"]}}, [SIGN]),
        "mail address of another user": ({"attributes": {"Email": ["boss@example.com"]}}, [SIGN]),
        "attribute two times": ({"extra": attribute("Email", "b@example.com")}, [SIGN]),
        "friendly name two times": ({"extra": attribute("X", "b", friendly=' FriendlyName="f"') + attribute("Y", "b", friendly=' FriendlyName="f"')}, [SIGN]),
        "short name": ({"user": "a"}, [SIGN]),
        "no signature": ({}, []),
        "other key": ({}, [SIGN | {"key": "other"}]),
        "changed assertion": ({}, [SIGN, {"replace": ">ada<", "by": ">boss<"}]),
        "changed response": ({}, [SIGN_RESPONSE, {"replace": ">ada<", "by": ">boss<"}]),
        "comment in the name": ({"user": "worker"}, [SIGN, {"replace": ">worker<", "by": ">work<!-- x -->er<"}]),
        "without a certificate": ({}, [SIGN | {"without_certificate": True}]),
        "SHA-1": ({}, [SIGN | {"algorithm": f"{SHA1}rsa-sha1", "digest": f"{SHA1}sha1"}]),
        "SHA-512": ({}, [SIGN | {"algorithm": f"{RSA}sha512", "digest": f"{XENC}sha512"}]),
        "inclusive canonical text": ({}, [SIGN | {"canonical": INCLUSIVE}]),
        "inclusive canonical response": ({}, [SIGN_RESPONSE | {"canonical": INCLUSIVE}]),
        "second assertion": ({}, [SIGN, {"replace": "</samlp:Response>", "by": f"{EVIL}</samlp:Response>"}]),
        "assertion in an extension": ({}, [SIGN, {"replace": "<samlp:Status>", "by": f"<samlp:Extensions>{EVIL}</samlp:Extensions><samlp:Status>"}]),
        "removed signature value": ({}, [SIGN, {"replace": "ds:SignatureValue", "by": "ds:Other"}]),
        "wrong reference": ({}, [SIGN, {"replace": 'URI="#_a', "by": 'URI="#_b'}]),
        "failed": ({"status": failure("Requester") + "</samlp:Status>"}, [SIGN]),
        "failed with a message": ({"status": failure("Responder") + "<samlp:StatusMessage>No &lt;way&gt;</samlp:StatusMessage></samlp:Status>"}, [SIGN]),
        "no status": ({"status": ""}, [SIGN]),
        "other version": ({"version": "1.1"}, [SIGN]),
        "expired": ({"end": -200}, [SIGN]),
        "expired in the drift": ({"end": -100}, [SIGN]),
        "too early": ({"start": 300}, [SIGN]),
        "wrong time": ({"conditions": '<saml:Conditions NotBefore="2026-01-01T00:00:00+01:00"/>'}, [SIGN]),
        "no conditions": ({"conditions": ""}, [SIGN]),
        "no statement": ({"statement": ""}, [SIGN]),
        "session expired": ({"session_end": -200}, [SIGN]),
        "no session index": ({"session": ""}, [SIGN]),
        "confirmation expired": ({"confirmation_end": -200}, [SIGN]),
        "other recipient": ({"recipient": "https://other.example.com/acs"}, [SIGN]),
        "other confirmation": ({"method": "holder-of-key"}, [SIGN]),
        "other audience": ({"audience": "https://other.example.com"}, [SIGN]),
        "no audience": ({"audience": ""}, [SIGN]),
        "other issuer": ({"issuer": "https://other.example.com"}, [SIGN]),
        "other issuer of the assertion": ({"assertion_issuer": "https://other.example.com"}, [SIGN]),
        "no issuer of the response": ({"issuer": None}, [SIGN]),
        "other destination": ({"destination": "https://other.example.com/acs"}, [SIGN]),
        "empty destination": ({"destination": ""}, [SIGN]),
        "no destination": ({"destination": None}, [SIGN]),
        "index.php as destination": ({"destination": f"{SITE}/index.php/auth/saml/acs"}, [SIGN]),
        "empty name": ({"user": ""}, [SIGN]),
        "qualifier": ({"name": QUALIFIER.format(f"{SITE}/metadata")}, [SIGN]),
        "other qualifier": ({"name": QUALIFIER.format("https://other.example.com")}, [SIGN]),
        "not in the schema": ({"root": ' Wrong="1"'}, [SIGN]),
        "encrypted without a key": ({}, [SIGN, ENCRYPT]),
        "document type": ({}, [SIGN, {"replace": '<?xml version="1.0"?>', "by": '<?xml version="1.0"?><!DOCTYPE a [<!ENTITY b "c">]>'}]),
        "not XML": ({}, [SIGN, {"replace": "</samlp:Response>", "by": ""}]),
    },
    "strict": {
        "all": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE]),
        "stored user": ({"user": "worker", "attributes": {"Avatar": ["javascript:x"]}}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE]),
        "no attribute with the name": ({"attributes": {"Login": None}}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE]),
        "AES-128": ({}, [ENCRYPT_NAME | {"algorithm": f"{XENC}aes128-cbc"}, SIGN, ENCRYPT | {"algorithm": f"{XENC}aes128-cbc"}, SIGN_RESPONSE]),
        "AES-256 in GCM": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT | {"algorithm": "http://www.w3.org/2009/xmlenc11#aes256-gcm"}, SIGN_RESPONSE]),
        "RSA 1.5": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT | {"transport": f"{XENC}rsa-1_5"}, SIGN_RESPONSE]),
        "key of another server": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT | {"key": "other"}, SIGN_RESPONSE]),
        "name with the key of another server": ({}, [ENCRYPT_NAME | {"key": "other"}, SIGN, ENCRYPT, SIGN_RESPONSE]),
        "name not encrypted": ({}, [SIGN, ENCRYPT, SIGN_RESPONSE]),
        "assertion not encrypted": ({}, [ENCRYPT_NAME, SIGN, SIGN_RESPONSE]),
        "assertion not signed": ({}, [ENCRYPT_NAME, ENCRYPT, SIGN_RESPONSE]),
        "response not signed": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT]),
        "assertion of another key": ({}, [ENCRYPT_NAME, SIGN | {"key": "sp"}, ENCRYPT, SIGN_RESPONSE]),
        "response of another key": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE | {"key": "sp"}]),
        "changed after the encryption": ({}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE, {"replace": "<xenc:CipherValue>", "by": "<xenc:CipherValue>AAAA"}]),
    },
    "fingerprint": {
        "wrong field": ({}, [SIGN]),
    },
    "loose": {
        "assertion": ({}, [SIGN]),
        "response": ({}, [SIGN_RESPONSE]),
        "encrypted": ({}, [SIGN, ENCRYPT]),
        "encrypted, signed response": ({}, [ENCRYPT, SIGN_RESPONSE]),
        "without a certificate": ({}, [SIGN | {"without_certificate": True}]),
        "other key": ({}, [SIGN | {"key": "other"}]),
        "no signature": ({}, []),
        "encrypted without a signature": ({}, [ENCRYPT]),
        "expired": ({"end": -900, "issuer": "x", "audience": "y", "destination": "z"}, [SIGN]),
        "empty name": ({"user": ""}, [SIGN]),
        "changed": ({}, [SIGN, {"replace": ">ada<", "by": ">boss<"}]),
    },
}

STATES = {
    "path": "/en/timesheet/",
    "own address": "https://time.example.com/en/timesheet/?a=b",
    "same host": "{}/en/timesheet/?a=b",
    "other host": "https://other.example.com/en/timesheet/",
    "no scheme": "//other.example.com/x",
    "backslash": "/\\other.example.com",
    "login page": "{}/auth/saml/login",
    "no path": "https://other.example.com",
    "empty": "",
    "text": "homepage",
}


def location(answer):
    return dict(answer[1]).get("Location", dict(answer[1]).get("location", ""))


def readable(answer, keys, base):
    """The message in an address, without the parts that are new each time."""
    status, headers, content = answer
    found = location(answer)
    # The pages of an error and of a redirect have the address too.
    if "SAML" not in found:
        return answer
    address, _, query = found.partition("?")
    lines = [address]
    signed = [part for part in query.split("&") if not part.startswith("Signature=")]
    for name, value in parse_qsl(query, keep_blank_values=True):
        if name.startswith("SAML"):
            value = zlib.decompress(base64.b64decode(value), -15).decode()
            if "EncryptedData" in value:
                lines.append("name: " + idp("decrypt", keys=keys, documents=[value])[0])
            value = re.sub(r'(ID|IssueInstant)="[^"]*"', r'\1=""', value)
            value = re.sub(r"(<xenc:CipherValue>)[^<]*", r"\1", value)
        elif name == "Signature":
            signed = [part for part in signed if part.split("=")[0] in {"SAMLRequest", "SAMLResponse", "RelayState", "SigAlg"}]
            algorithm = dict(parse_qsl(query))["SigAlg"]
            text = "&".join(signed)
            # The setting `lowercaseUrlencoding` changes only the text that is signed.
            query_text = {"text": text.replace("+", "%20"), "signature": value, "algorithm": algorithm}
            value = "valid" if idp("verify", keys=keys, queries=[query_text])[0] else "wrong"
        lines.append(f"{name}: {value}")
    kept = [(name, value) for name, value in headers if name.lower() != "location"]
    return status, [*kept, ("Location", "\n".join(lines).replace(base, "SERVER"))], ""


def acs(client, message, state=None):
    form = {"SAMLResponse": message} | ({} if state is None else {"RelayState": state})
    return client.request("POST", "/auth/saml/acs", form)


class Case:
    def __init__(self, comparison, accounts, keys, setting):
        self.comparison, self.accounts, self.keys, self.setting = comparison, accounts, keys, setting

    def check(self, name, clients, answers):
        answers = [readable(answer, self.keys, client.base) for client, answer in zip(clients, answers)]
        self.comparison.check(f"{self.setting} - {name}", clients, answers)

    def messages(self, cases):
        texts = {name: {"xml": response(**case[0]), "steps": case[1]} for name, case in cases.items()}
        return idp("messages", keys=self.keys, cases=texts)

    def pages(self):
        for name, method, path in [
            ("login page", "GET", "/en/login"), ("metadata", "GET", "/auth/saml/metadata"), ("start", "GET", "/auth/saml/login"),
            ("start in a language", "GET", "/de/auth/saml/login"), ("answer without a message", "POST", "/auth/saml/acs"),
            ("answer with GET", "GET", "/auth/saml/acs"), ("logout", "GET", "/auth/saml/logout"), ("form", "POST", "/en/login_check"),
            ("lost password", "GET", "/en/resetting/request"),
        ]:
            clients = new_clients()
            answers = [client.request(method, path, {} if method == "POST" else None) for client in clients]
            if name == "metadata":
                answers = [self.metadata(answer) for answer in answers]
            self.check(name, clients, answers)
        for name, path in [("page", "/en/timesheet/"), ("long address", "/en/timesheet/?searchTerm=" + "a" * 90)]:
            clients = new_clients()
            for step, page in [("first", path), ("start", "/auth/saml/login")]:
                self.check(f"start from a {name}, {step}", clients, [client.request("GET", page) for client in clients])

    def metadata(self, answer):
        status, headers, content = answer
        lines = []
        if "SignatureValue" in content:
            lines.append(f"signature: {idp('metadata', keys=self.keys, documents=[content])[0]}")
        content = re.sub(r'validUntil="[^"]*"', "", content)
        content = re.sub(r"(ID=\"|URI=\"#)[^\"]*", r"\1", content)
        content = re.sub(r"(<ds:(?:DigestValue|SignatureValue)>)[^<]*", r"\1", content)
        # The spaces in a signature have no meaning.
        content = re.sub(r"\s+(?=<(?:/?ds:(?:Sig|Ref|KeyInfo|Can)))", "", content) if lines else content
        return status, headers, "\n".join([*lines, content])

    def sign_ins(self):
        cases = CASES[self.setting]
        messages = self.messages(cases)
        for name, case in cases.items():
            clients, answers, rows = new_clients(), [], []
            for client in clients:
                self.accounts.reset(*case[2:])
                answers.append([acs(client, messages[name])])
                for path in ["/auth/saml/login" if location(answers[-1][0]).endswith("/login") else "/en/homepage", "/en/profile/" + quote(case[0].get("user", "ada"))]:
                    answers[-1].append(client.request("GET", path))
                client.cookies.pop("KIMAI_SESSION", None)
                answers[-1].append(client.request("GET", "/en/homepage"))
                rows.append((200, [], sql(ROWS)))
            for step, pair in zip(["sign-in", "next page", "profile", "remembered"], zip(*answers)):
                self.check(f"{name}, {step}", clients, pair)
            self.check(f"{name}, database", clients, rows)
            if os.environ.get("SHOW"):
                print(self.setting, name, answers[0][0][0], location(answers[0][0]))

    def states(self):
        """The page after the sign-in, and a message that comes two times."""
        cases = {name: ({"user": "worker"}, [SIGN]) for name in STATES}
        messages = self.messages(cases)
        for name, state in STATES.items():
            clients = new_clients()
            self.check(f"state {name}", clients, [acs(client, messages[name], state.format(client.base)) for client in clients])
            clients = new_clients()
            self.check(f"state {name}, again", clients, [acs(client, messages[name]) for client in clients])

    def two_factor(self):
        """A user with an authenticator app needs the code too."""
        message = self.messages({"two factors": ({"user": "worker"}, [SIGN])})["two factors"]
        self.accounts.reset()
        sql("UPDATE kimai2_users SET totp_enabled = 1, totp_secret = 'JBSWY3DPEHPK3PXP' WHERE username = 'worker';")
        clients = new_clients()
        self.check("two factors, sign-in", clients, [acs(client, message) for client in clients])
        for path in ["/en/homepage", "/en/auth/2fa", "/en/timesheet/"]:
            self.check(f"two factors, {path}", clients, [client.request("GET", path) for client in clients])
        sql("UPDATE kimai2_users SET totp_enabled = 0, totp_secret = NULL WHERE username = 'worker';")

    def signed_query(self, parameter, xml, key=None, state=None, algorithm=f"{RSA}sha256"):
        compressed = zlib.compressobj(9, zlib.DEFLATED, -15)
        value = base64.b64encode(compressed.compress(xml.encode()) + compressed.flush()).decode()
        query = [(parameter, value)] + ([("RelayState", state)] if state else [])
        if key:
            query.append(("SigAlg", algorithm))
            text = "&".join(f"{name}={quote_plus(part)}" for name, part in query)
            query.append(("Signature", idp("sign", keys=self.keys, queries=[{"text": text, "key": key, "algorithm": algorithm}])[0]))
        return urlencode(query)

    def logouts(self, case):
        def message(kind, body, issuer=IDP, destination=f"{SITE}/logout", more=""):
            return (
                f'<samlp:Logout{kind} xmlns:samlp="urn:oasis:names:tc:SAML:2.0:protocol" xmlns:saml="urn:oasis:names:tc:SAML:2.0:assertion"'
                f' ID="_l" Version="2.0" IssueInstant="{moment(0)}" Destination="{destination}"{more}><saml:Issuer>{issuer}</saml:Issuer>{body}</samlp:Logout{kind}>')

        name = "<saml:NameID>worker</saml:NameID>"
        done = f'<samlp:Status><samlp:StatusCode Value="{SUCCESS}"/></samlp:Status>'
        request, answer = message("Request", name), message("Response", done)
        query = self.signed_query
        queries = {
            "plain": "", "request": query("SAMLRequest", request), "signed request": query("SAMLRequest", request, "idp", "/x y"),
            "request with SHA-1": query("SAMLRequest", request, "idp", None, f"{SHA1}rsa-sha1"),
            "request with a wrong signature": query("SAMLRequest", request, "other"),
            "request without a name": query("SAMLRequest", message("Request", ""), "idp"),
            "request of another issuer": query("SAMLRequest", message("Request", name, "x"), "idp"),
            "request for another address": query("SAMLRequest", message("Request", name, destination="https://other.example.com"), "idp"),
            "old request": query("SAMLRequest", message("Request", name, more=f' NotOnOrAfter="{moment(-10)}"'), "idp"),
            "request not in the schema": query("SAMLRequest", message("Request", name, more=' Wrong="1"'), "idp"),
            "response": query("SAMLResponse", answer), "signed response": query("SAMLResponse", answer, "idp"),
            "response with a wrong signature": query("SAMLResponse", answer, "other"),
            "not a message": "SAMLRequest=abc", "not a response": "SAMLResponse=abc",
        }
        messages = self.messages({key: case for key in queries})
        for key, query_text in queries.items():
            clients = new_clients()
            self.accounts.reset()
            for client in clients:
                acs(client, messages[key])
            for step, path in [("logout", f"/en/logout?{query_text}"), ("next page", "/en/homepage")]:
                self.check(f"logout {key}, {step}", clients, [client.request("GET", path) for client in clients])


def one_line(pem):
    return "".join(line for line in pem.splitlines() if not line.startswith("-"))


def main():
    comparison = Comparison()
    keys = idp("keys", names=["idp", "sp", "other"])
    names = {
        "IDP_CERTIFICATE": one_line(keys["idp"]["certificate"]), "OTHER_CERTIFICATE": one_line(keys["other"]["certificate"]),
        "SP_CERTIFICATE": one_line(keys["sp"]["certificate"]), "IDP_FINGERPRINT": keys["idp"]["fingerprint"],
        "SP_KEY": json.dumps(keys["sp"]["key"]),
    }
    wanted = [name for name in sys.argv[1:] if not name.startswith("-")] or list(CASES)
    with Accounts() as accounts:
        for setting in wanted:
            with servers(settings_file(FILES / f"{setting}.yaml", names)):
                case = Case(comparison, accounts, keys, setting)
                case.pages()
                case.sign_ins()
                if setting == "plain":
                    case.states()
                    case.two_factor()
                    case.logouts(({"user": "worker"}, [SIGN]))
                elif setting == "strict":
                    case.logouts(({"user": "worker"}, [ENCRYPT_NAME, SIGN, ENCRYPT, SIGN_RESPONSE]))
                else:
                    case.logouts(({"user": "worker"}, [SIGN]))
    return comparison.report()


if __name__ == "__main__":
    sys.exit(main())
