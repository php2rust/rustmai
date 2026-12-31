#!/usr/bin/env python3
"""Compares the limits that survive a new start.

    python3 compare/limits.py

It needs the variables of `external.py`. The script sends session ids that
nobody has, more than an address can send in an hour. Then it starts the port
again, which must still refuse the next one. It starts the port
itself and deletes its counts, and it clears the cache of Kimai at the end, so
use only a test installation.
"""

import sys
import uuid
from concurrent.futures import ThreadPoolExecutor

from external import servers, shell
from sign_in import PORT, REFERENCE, Client

LIMIT = 250


def status(address):
    client = Client(address)
    client.cookies["KIMAI_SESSION"] = uuid.uuid4().hex
    return client.request("GET", "/en/login")[0]


def statuses(address):
    # One after the other, because both servers count without a lock.
    return [status(address) for _ in range(LIMIT + 5)]


def main():
    addresses = [REFERENCE, PORT]
    with servers("kimai: {}"):
        shell("KIMAI_SHELL", "rm -rf /opt/kimai/var/cache/prod/pools")
        with ThreadPoolExecutor(2) as pool:
            reference, port = pool.map(statuses, addresses)
    print("the first refusal:", *(found.index(400) if 400 in found else None for found in (reference, port)))
    # Kimai starts with an empty cache, so only the port can keep the count here.
    with servers("kimai: {}", keep_counts=True):
        again = status(PORT)
    print("after a new start:", again)
    is_same = reference == port and 400 in port and again == 400
    print("the limits are the same" if is_same else "DIFFERENT")
    return 0 if is_same else 1


if __name__ == "__main__":
    sys.exit(main())
