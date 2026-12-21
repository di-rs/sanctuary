#!/bin/sh
set -eu

manager=$(node -p 'require("./package.json").packageManager')
npx --yes --package="$manager" --call '
  GITHUB_STEP_SUMMARY=/dev/null uv run --locked --only-group pr-review \
    python ../../.github/scripts/dependency_audit.py frontend --project . &&
  pnpm install --frozen-lockfile
'
