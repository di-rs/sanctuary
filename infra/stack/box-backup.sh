#!/bin/sh
# Give the box copier a login that can use only the box records. Everything here can be repeated.
set -eu
PGPASSWORD=$(cat /state/admin)
export PGPASSWORD
psql -Xq -v ON_ERROR_STOP=1 -v password="$(cat /state/box_backup)" -h postgres -U postgres -d boxie <<'SQL'
SELECT 'CREATE ROLE box_backup' WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'box_backup')\gexec
ALTER ROLE box_backup LOGIN PASSWORD :'password';
GRANT CONNECT ON DATABASE boxie TO box_backup;
GRANT SELECT, INSERT, UPDATE ON boxes TO box_backup;
GRANT SELECT ON box_runs, box_copies TO box_backup;
SQL
