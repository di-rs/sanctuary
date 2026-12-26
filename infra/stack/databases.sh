#!/bin/sh
# Give Boxie a login that can open only its own database. Everything here can be repeated.
set -eu
role() {
    printf "SELECT 'CREATE ROLE %s' WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = '%s')\\\\gexec\n" "$1" "$1"
    printf "ALTER ROLE %s LOGIN PASSWORD '%s';\n" "$1" "$(cat "/state/$1")"
}
database() {
    printf "SELECT 'CREATE DATABASE %s OWNER %s' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = '%s')\\\\gexec\n" "$1" "$2" "$1"
    printf 'REVOKE ALL ON DATABASE %s FROM PUBLIC;\n' "$1"
}
PGPASSWORD=$(cat /state/admin)
export PGPASSWORD
{
    role boxie
    database boxie boxie
} | psql -Xq -v ON_ERROR_STOP=1 -h postgres -U postgres -d postgres
