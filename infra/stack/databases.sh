#!/bin/sh
# Give Boxie and Temporal separate logins that cannot open each other's databases.
set -eu
role() {
    printf "CREATE ROLE %s LOGIN PASSWORD '%s';\n" "$1" "$(cat "/state/$1")"
}
database() {
    printf 'CREATE DATABASE %s OWNER %s;\nREVOKE ALL ON DATABASE %s FROM PUBLIC;\n' "$1" "$2" "$1"
}
{
    role boxie
    role temporal
    database boxie boxie
    database temporal temporal
    database temporal_visibility temporal
} | psql -Xq -v ON_ERROR_STOP=1 -U postgres -d postgres
