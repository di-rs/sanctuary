#!/bin/sh
# Give Boxie and Temporal separate logins that cannot open each other's databases.
# Everything here can be repeated.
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
    role temporal
    database boxie boxie
    database temporal temporal
    database temporal_visibility temporal
} | psql -Xq -v ON_ERROR_STOP=1 -h postgres -U postgres -d postgres
