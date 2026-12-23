#!/bin/sh
set -eu
password=$(cat /state/temporal/postgres)
for kind in temporal visibility; do
    database=temporal
    if [ "$kind" = visibility ]; then database=temporal_visibility; fi
    # The Temporal schema tool preserves an already-upgraded version.
    SQL_PASSWORD="$password" temporal-sql-tool --plugin postgres12 --ep postgres --port 5432 --user postgres --db "$database" setup-schema -v 0.0
    SQL_PASSWORD="$password" temporal-sql-tool --plugin postgres12 --ep postgres --port 5432 --user postgres --db "$database" update-schema -d "/etc/temporal/schema/postgresql/v12/$kind/versioned"
done
