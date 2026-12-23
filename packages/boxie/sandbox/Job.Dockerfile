FROM rust:slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS shish
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --locked --release --package shish && cp target/release/shish /shish

FROM ubuntu:24.04@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
RUN apt-get update && apt-get install -y --no-install-recommends \
    bash coreutils diffutils findutils gawk grep gzip jq libgcc-s1 sed tar \
    && rm -rf /var/lib/apt/lists/*
COPY --from=shish /shish /usr/local/bin/shish
ENV HOME=/workspace LANG=C.UTF-8 SANCTUARY_LOG_LEVEL=off
USER 65534:65534
WORKDIR /workspace
