FROM rust:bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS rust
FROM ghcr.io/astral-sh/uv:0.13.13@sha256:b22461f453ec935bce4a4c3f81f6a0b108868936a28d19ba268187a561bb27af AS uv
FROM ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd
COPY --from=rust /usr/local/cargo/bin/rustup /usr/local/bin/rustup
COPY --from=uv /uv /usr/local/bin/uv
ENV UV_PYTHON_INSTALL_DIR=/opt/python
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git build-essential cmake clang pkg-config libssl-dev && rm -rf /var/lib/apt/lists/* && \
    ln -s rustup /usr/local/bin/cargo && ln -s rustup /usr/local/bin/rustc && \
    uv venv --python 3.15 /opt/catalog && uv pip install --python /opt/catalog/bin/python 'pydantic>=2.14,<3'
COPY infra/control/build_bundle.py /usr/local/bin/build_bundle.py
WORKDIR /source
RUN mkdir -p /work && chown 65532:65532 /work
ENTRYPOINT ["/opt/catalog/bin/python", "/usr/local/bin/build_bundle.py"]
