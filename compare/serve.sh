#!/bin/sh
# Starts the debug build of the port on the port in $1. DATABASE_URL and
# APP_SECRET must have the values of the reference.
root=$(cd "$(dirname "$0")/.." && pwd)
export STATIC_DIR="$root/static" LISTEN_ADDR="127.0.0.1:$1"
exec "$root/target/debug/kimai-rs"
