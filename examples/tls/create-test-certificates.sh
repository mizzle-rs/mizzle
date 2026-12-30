#!/usr/bin/env bash
# Creates the certificates of the test Postgres with TLS (`postgres-tls` in
# compose.yaml) in `test-certificates/`, unless they are there already.
# `mise run db:up` runs it. Git ignores the folder, so no private key is
# committed. For new certificates, delete the folder, run it again and restart
# the container.
set -euo pipefail
cd "$(dirname "$0")"

# The last file that this script writes.
if [ -f test-certificates/server.crt ]; then
  exit 0
fi
mkdir -p test-certificates
cd test-certificates

days=36500
root_keys=$(mktemp -d)
trap 'rm -rf "$root_keys"' EXIT

# Writes a self-signed root certificate to `$1.crt`. Its key is thrown away at
# the end, so nobody can sign another certificate with it.
create_root() {
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -noenc \
    -days "$days" -subj "/CN=mizzle test $1" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign" \
    -keyout "$root_keys/$1.key" -out "$1.crt"
}

create_root root
# It signs nothing: a client that trusts only this one must refuse the server.
create_root other-root

# The server certificate is valid for the name `localhost`, and for no address.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -noenc \
  -days "$days" -subj "/CN=localhost" \
  -CA root.crt -CAkey "$root_keys/root.key" \
  -addext "basicConstraints=critical,CA:FALSE" \
  -addext "subjectAltName=DNS:localhost" \
  -keyout server.key -out server.crt
