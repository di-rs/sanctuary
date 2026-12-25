FROM rust:slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS shish
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --locked --release --package shish && cp target/release/shish /shish

FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS job
RUN apt-get update && apt-get install -y --no-install-recommends \
    bash coreutils diffutils findutils gawk grep gzip jq libgcc-s1 sed tar \
    && rm -rf /var/lib/apt/lists/*
COPY --from=shish /shish /usr/local/bin/shish
ENV HOME=/workspace LANG=C.UTF-8 SANCTUARY_LOG_LEVEL=off
USER 65534:65534
WORKDIR /workspace

# Match the Ubuntu 24.04 GitHub runner that builds the native Linux binaries.
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09 AS terminal
RUN apt-get update && apt-get install -y --no-install-recommends \
    bash coreutils findutils grep sed gawk less libgcc-s1 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=shish /shish /usr/local/bin/shish
COPY packages/boxie/sandbox/fixtures/ /opt/fixtures/
COPY packages/boxie/sandbox/shell.sh packages/boxie/sandbox/artifact-builtins.bash /opt/boxie/
RUN chmod 0555 /opt/boxie/shell.sh
USER 65534:65534
WORKDIR /workspace
ENTRYPOINT ["/opt/boxie/shell.sh"]
