# Optional local builder; PR CI builds directly on Ubuntu 24.04.
FROM rust:slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
COPY . .
ARG CLI=echo
RUN cargo build --release --locked --workspace --bin "$CLI" \
    && mkdir /out && cp "target/release/$CLI" "/out/$CLI"
FROM scratch
COPY --from=build /out/ /
