#!/bin/sh
# Starts the debug build of the port on the port in $1. DATABASE_URL and
# APP_SECRET must have the values of the reference. PROGRAM is the name of
# another program, such as `rustmai-with-example`.
root=$(cd "$(dirname "$0")/.." && pwd)
export DATA_DIR="$root/compare/out/data" INVOICE_DOCUMENT_DIR="$root/compare/out/invoices"
export STATIC_DIR="$root/static" LISTEN_ADDR="127.0.0.1:$1"
exec "$root/target/debug/${PROGRAM:-kimai-rs}"
