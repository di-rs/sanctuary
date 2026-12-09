FROM rust:bookworm@sha256:ade39a710ef85f3506cffcfec3e8a24ba090badef1dff2fb798f71d878833fea AS rust
FROM ghcr.io/astral-sh/uv:0.13.10@sha256:a3ea1357342c1a4bf9a0c53a3deb1b55379aefa037338d8113d5771efa01774f AS uv
FROM ubuntu:24.04@sha256:562111b88caa79c71391c0c4d3c2114a7d5c35915c20561fd893cb1e07929e6b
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
