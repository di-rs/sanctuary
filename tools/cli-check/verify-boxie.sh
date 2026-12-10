#!/usr/bin/env bash
set -euo pipefail

if [[ $(uname -s) == Darwin ]]; then
    : "${BOXIE_VM:?Set BOXIE_VM to a local Linux amd64 Lima instance with Docker and the runsc runtime}"
    command -v limactl >/dev/null || { echo "limactl is required to run verify-boxie from macOS" >&2; exit 1; }
    # The guest shell expands $work and runs its cleanup trap inside the VM.
    # shellcheck disable=SC2016
    git ls-files --cached --others --exclude-standard --deduplicate -z |
        while IFS= read -r -d '' path; do
            if [[ -e "$path" || -L "$path" ]]; then printf '%s\0' "$path"; fi
        done |
        tar --null -T - -cf - |
        limactl shell --workdir /tmp -- "$BOXIE_VM" sh -ec '
            work=$(mktemp -d)
            trap '\''rm -rf -- "$work"'\'' EXIT
            tar -xf - -C "$work"
            cd "$work"
            make verify-boxie
        '
    exit
fi

if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    echo "verify-boxie requires a local Linux amd64 VM or host" >&2
    exit 1
fi
make verify-local-docker
docker compose version
if [[ $(docker info --format '{{if index .Runtimes "runsc"}}registered{{end}}') != registered ]]; then
    echo "Register runsc in this disposable Docker Engine before running verify-boxie" >&2
    exit 1
fi

docker build --builder "$(docker context show)" --file packages/boxie/sandbox/Dockerfile --tag boxie-sandbox:lifecycle .
docker build --builder "$(docker context show)" --file infra/images/App.Dockerfile --target boxie --build-arg PACKAGE=boxie --tag boxie:lifecycle .
docker build --builder "$(docker context show)" --file infra/images/App.Dockerfile --target playground --build-arg PACKAGE=cli-playground --tag cli-playground:lifecycle .
echo_package='echo'
if [[ -f buildins/echor/Cargo.toml ]]; then echo_package=echor; fi
cargo build --locked --release --package "$echo_package" --target-dir target
export BOXIE_NATIVE_BINARY="$PWD/target/release/$echo_package"
uv sync --locked --all-packages
pnpm --dir tools/cli-playground/frontend install --frozen-lockfile
pnpm --dir tools/cli-playground/frontend exec playwright install --only-shell chromium
uv run --locked --all-packages pytest -m integration \
    packages/boxie/tests/integration/test_lifecycle.py tools/cli-playground/tests/test_native.py
