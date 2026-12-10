FROM rust:bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS rust-base
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
ENV CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_STRIP=symbols

FROM rust-base AS clis
ARG CLI_PACKAGES
ENV CARGO_TARGET_DIR=/build
RUN --mount=type=bind,target=/src \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build \
    set -ef; set -- --bins; \
    if [ -n "$CLI_PACKAGES" ]; then \
      set --; for name in $CLI_PACKAGES; do set -- "$@" --bin "$name"; done; \
    fi; \
    cargo -Z unstable-options build --locked --workspace "$@" --artifact-dir /out

FROM rust-base AS verify-linux
ARG TARGETPLATFORM
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends \
        binutils bsdextrautils bzip2 coreutils cpio debianutils diffutils \
        dos2unix fd-find file findutils gettext-base grep gzip \
        hostname jq libxml2-utils moreutils patch pkg-config procps psmisc \
        python3 ripgrep sed tar tree unzip util-linux \
        xxd xz-utils zip zstd && rm -rf /var/lib/apt/lists/*
ENV HOME=/verify CARGO_HOME=/verify/cargo CARGO_TARGET_DIR=/verify/target
RUN groupadd --gid 65532 verifier && \
    useradd --uid 65532 --gid verifier --home-dir /verify --create-home verifier && \
    install -d -o verifier -g verifier /verify/cargo
USER 65532:65532
RUN --mount=type=bind,target=/src \
    --mount=type=cache,id=sanctuary-verify-linux-registry,target=/verify/cargo/registry,uid=65532,gid=65532,sharing=locked \
    --mount=type=cache,id=sanctuary-verify-linux-${TARGETARCH},target=/verify/target,uid=65532,gid=65532,sharing=locked \
    echo "Verifying $TARGETPLATFORM" && \
    cargo build --locked --workspace --all-features --bins && \
    cargo test --locked --workspace --all-features && \
    /usr/bin/fdfind --version && /usr/bin/jq -en '1 == 1' && /usr/bin/cpio --version && \
    python3 tools/cli-check/verify-linux-references.py /verify/target/debug buildins && \
    /usr/bin/cat --version && /usr/bin/grep --version && /usr/bin/find --version && \
    bash tools/cli-check/verify-gnu.sh /verify/target/debug

FROM ghcr.io/voidzero-dev/vite-plus:1.2.0 AS frontend
WORKDIR /frontend
COPY --chown=vp:vp tools/cli-playground/frontend/ ./
RUN vp install --frozen-lockfile && vp build --outDir /frontend/dist

FROM ghcr.io/astral-sh/uv:0.13.0 AS uv
FROM python:3.15-slim AS python
COPY --from=uv /uv /usr/local/bin/uv
WORKDIR /app
COPY pyproject.toml uv.lock .python-version ./
COPY packages/boxie/ packages/boxie/
COPY tools/cli-playground/ tools/cli-playground/
RUN uv sync --frozen --package cli-playground --package boxie-test-support --no-dev --no-python-downloads

FROM python:3.15-slim
WORKDIR /app/tools/cli-playground
COPY --from=python /app /app
COPY --from=clis /out/ /opt/artifact/
COPY --from=frontend /frontend/dist/ /app/tools/cli-playground/src/cli_playground/static/
COPY packages/boxie/sandbox/fixtures/ /opt/fixtures/
COPY buildins/addr2line/tests/inputs/sample.elf /opt/fixtures/sample.elf
COPY buildins/nm/tests/inputs/common.elf /opt/fixtures/common.elf
COPY buildins/ranlib/tests/inputs/library.a /opt/fixtures/library.a
COPY buildins/strip/tests/inputs/debug.elf /opt/fixtures/debug.elf
ENV PATH="/app/.venv/bin:/usr/local/bin:/usr/bin:/bin" PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1
RUN install -d -o 1000 -g 1000 -m 0700 /var/lib/playground-sessions
USER 1000:1000
CMD ["python", "-m", "tests.dev_server"]
