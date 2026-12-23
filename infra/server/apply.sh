#!/bin/bash
# Start or update Boxie from this checkout, with the images release.env names. Running jobs are left alone.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export BOXIE_RELEASE=${1:?pass a release name}
project=${SANCTUARY_PROJECT:-sanctuary}

set -a
# shellcheck source=/dev/null
. "${SANCTUARY_RELEASE_FILE:-./release.env}"
set +a
for image in "${BOXIE_IMAGE:?release.env names no image}" "${BOXIE_JOB_IMAGE:?}" "${BOXIE_TERMINAL_IMAGE:?}"; do
    docker image inspect "$image" >/dev/null 2>&1 || docker pull --quiet "$image"
done

BOXIE_JOB_IMAGE_ID=$(docker image inspect --format '{{.Id}}' "$BOXIE_JOB_IMAGE")
BOXIE_TERMINAL_IMAGE_ID=$(docker image inspect --format '{{.Id}}' "$BOXIE_TERMINAL_IMAGE")
BOXIE_DATA_DIR=$(docker info --format '{{.DockerRootDir}}')/volumes/${project}_data/_data
BOXIE_PORT=${BOXIE_PORT:-8090}
export BOXIE_JOB_IMAGE_ID BOXIE_TERMINAL_IMAGE_ID BOXIE_DATA_DIR BOXIE_PORT
docker compose --project-name "$project" up --detach --remove-orphans --wait --wait-timeout 300
