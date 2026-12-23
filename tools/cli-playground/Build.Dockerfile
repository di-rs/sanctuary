# Optional local builder; PR CI builds directly on Ubuntu 24.04.
FROM rust:slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS build
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
COPY . .
ARG CLI=echo
RUN cargo build --release --locked --workspace --bin "$CLI" \
    && mkdir /out && cp "target/release/$CLI" "/out/$CLI"
FROM scratch
COPY --from=build /out/ /
