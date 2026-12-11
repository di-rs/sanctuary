FROM rust:bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS rust-base
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show
ENV CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_STRIP=symbols

FROM rust-base AS clis
ARG CLI_PACKAGES
ARG CLI_PROFILE=cli-dist
ENV CARGO_TARGET_DIR=/build
RUN --mount=type=bind,target=/src \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build \
    set -ef; set -- --bins; \
    if [ -n "$CLI_PACKAGES" ]; then \
      set --; for name in $CLI_PACKAGES; do set -- "$@" --bin "$name"; done; \
    fi; \
    cargo -Z unstable-options build --locked --profile "$CLI_PROFILE" --workspace "$@" --artifact-dir /out

# The Bookworm sd predates the catalog's streaming and across modes.
FROM rust-base AS sd-reference
RUN cargo install --locked --git https://github.com/chmln/sd \
    --rev 44febdf86343c653255ae4f20f5e1882dad6be17 --root /upstream sd-cli
COPY tools/cli-check/verify-sd.sh /tmp/verify-sd.sh
RUN sh /tmp/verify-sd.sh /upstream/bin/sd

# Bookworm bat predates the catalog's numbered pipes and relative line ranges.
FROM scratch AS bat-amd64
ADD --checksum=sha256:350b244087c555d316f82c3c2ee45e3273b4dac2530890be892452eb8aa3d22c https://github.com/sharkdp/bat/releases/download/v0.27.0/bat-v0.27.0-x86_64-unknown-linux-musl.tar.gz /bat.tar.gz

FROM scratch AS bat-arm64
ADD --checksum=sha256:4a071fc6bcf3cd6eca70981b172cf0f0e25ba8caa286daddaf4303576172f9bd https://github.com/sharkdp/bat/releases/download/v0.27.0/bat-v0.27.0-aarch64-unknown-linux-musl.tar.gz /bat.tar.gz

FROM bat-${TARGETARCH} AS bat-archive

FROM ghcr.io/jqlang/jq:1.8.2@sha256:b9c68867e5766576263a222e91db3de422d802069c7af70440e667a95344e486 AS jq-reference

# PyYAML 6.0.4 determines how the upstream yq 4.4.5 reference merges YAML keys.
FROM scratch AS pyyaml-amd64
ADD --checksum=sha256:622aa875fa6533f25fedcffe23079357d65a690d462200afed5d8e9d0e01ebee \
    https://files.pythonhosted.org/packages/9d/3e/c1c307b6c03e4ea7d86f166f14920ead07aecc35e88d873814d12aa2da66/pyyaml-6.0.4-cp311-cp311-manylinux2014_x86_64.manylinux_2_17_x86_64.manylinux_2_28_x86_64.whl /wheels/

FROM scratch AS pyyaml-arm64
ADD --checksum=sha256:71bb5b87465d88d1dfc577115af6d435bff9b26f2512936f610c26aa55966028 \
    https://files.pythonhosted.org/packages/fa/88/d99fc8f2cfb33ab7786fb3f6da90eddc1ed9709196bffcb4a487d7f53844/pyyaml-6.0.4-cp311-cp311-manylinux2014_aarch64.manylinux_2_17_aarch64.manylinux_2_28_aarch64.whl /wheels/

FROM pyyaml-${TARGETARCH} AS pyyaml-wheel

FROM rust-base AS coreutils-reference
RUN apt-get update && apt-get install -y --no-install-recommends \
        libacl1-dev libattr1-dev libcap-dev libgmp-dev libselinux1-dev && \
    install -d -o nobody -g nogroup /tmp/coreutils-build /tmp/coreutils-install
ADD --chmod=0444 --checksum=sha256:a480198559733e9b3da999e90543ac6f888a2caa544d8d664c5a1f17e528e210 \
    https://ftp.gnu.org/gnu/coreutils/coreutils-9.12.tar.xz /tmp/coreutils.tar.xz
USER nobody:nogroup
WORKDIR /tmp/coreutils-build
RUN tar -xf /tmp/coreutils.tar.xz --strip-components=1 && \
    ./configure --prefix=/usr --enable-install-program=arch && \
    make -j4 && make DESTDIR=/tmp/coreutils-install install-exec

FROM rust-base AS pkgconf-reference
ADD --chmod=0444 --checksum=sha256:d0cd841bc8e55b9da888106c00dc256d05b7d1d8e5a46f4be4eb4c5125bd2dc4 \
    https://github.com/pkgconf/pkgconf/releases/download/pkgconf-3.0.11/pkgconf-3.0.11.tar.xz /tmp/pkgconf.tar.xz
USER nobody:nogroup
WORKDIR /tmp
RUN mkdir pkgconf-build && cd pkgconf-build && tar -xf /tmp/pkgconf.tar.xz --strip-components=1 && \
    ./configure --disable-shared --enable-static --with-system-libdir=/usr/lib --with-system-includedir=/usr/include && \
    make -j4 pkgconf && test "$(./pkgconf --version)" = '3.0.11'

FROM rust-base AS verify-linux
ARG TARGETPLATFORM
RUN apt-get update && apt-get install -y --no-install-recommends \
        acl attr bc binutils brotli bsdextrautils bzip2 \
        coreutils cpio dc debianutils diffutils dos2unix e2fsprogs fd-find \
        file findutils gettext-base grep gzip hostname libxml2-utils \
        llvm lz4 mawk miller moreutils ncal ncurses-bin \
        parallel patch patchelf pciutils pkg-config plocate procps \
        psmisc pv python3 python3-argcomplete python3-tomlkit python3-venv \
        python3-xmltodict ripgrep rsync sed \
        tar time tree unzip usbutils util-linux xxd \
        xz-utils zip && rm -rf /var/lib/apt/lists/*
ADD --checksum=sha256:4e8b4e54979b26554c72a7e669009017a7fdd3fb00bbae0b26f82a86636c289f \
    https://files.pythonhosted.org/packages/fd/38/cca2b04f284c788ded19a9401e3049fd1f82d0467c1d6bd361915a77c063/yq-4.4.5-py3-none-any.whl \
    /tmp/yq-4.4.5-py3-none-any.whl
RUN --mount=type=bind,from=pyyaml-wheel,source=/wheels,target=/tmp/pyyaml \
    python3 -m venv --system-site-packages /opt/yq-reference && \
    /opt/yq-reference/bin/pip install --no-index /tmp/pyyaml/*.whl /tmp/yq-4.4.5-py3-none-any.whl && \
    /opt/yq-reference/bin/python -c 'import yaml; assert yaml.__version__ == "6.0.4" and yaml.__with_libyaml__' && \
    ln -s /opt/yq-reference/bin/yq /usr/bin/yq && /usr/bin/yq --version
RUN --mount=type=bind,from=bat-archive,source=/bat.tar.gz,target=/tmp/bat.tar.gz \
    tar -xOzf /tmp/bat.tar.gz --wildcards '*/bat' > /usr/bin/batcat && \
    chmod 0755 /usr/bin/batcat && /usr/bin/batcat --version
COPY --from=pkgconf-reference /tmp/pkgconf-build/pkgconf /opt/sanctuary-references/pkgconf-3.0.11
COPY --from=sd-reference /upstream/bin/sd /usr/bin/sd
COPY --from=jq-reference /jq /usr/bin/jq
COPY --from=coreutils-reference /tmp/coreutils-install/usr/bin/ /usr/bin/
COPY --from=coreutils-reference /tmp/coreutils-install/usr/libexec/ /usr/libexec/
ENV HOME=/verify CARGO_HOME=/verify/cargo CARGO_TARGET_DIR=/verify/target
RUN groupadd --gid 65532 verifier && \
    useradd --uid 65532 --gid verifier --home-dir /verify --create-home verifier && \
    install -d -o verifier -g verifier /verify/cargo
USER 65532:65532
# Every checkout uses /src, so compiled workspace artifacts must stay local to this build.
RUN --mount=type=bind,target=/src \
    --mount=type=cache,id=sanctuary-verify-linux-registry,target=/verify/cargo/registry,uid=65532,gid=65532,sharing=locked \
    echo "Verifying $TARGETPLATFORM" && \
    cargo build --locked --workspace --all-features --bins && \
    RUST_TEST_THREADS=2 cargo test --locked --workspace --all-features && \
    /usr/bin/fdfind --version && /usr/bin/jq -en '9007199254740993 != 9007199254740992.0' && /usr/bin/cpio --version && \
    python3 tools/cli-check/verify-linux-references.py /verify/target/debug buildins && \
    /usr/bin/cat --version && /usr/bin/grep --version && /usr/bin/find --version && \
    bash tools/cli-check/verify-gnu.sh /verify/target/debug && \
    rm -rf "$CARGO_TARGET_DIR"

FROM ghcr.io/voidzero-dev/vite-plus:1.10.0@sha256:957b6ca9cd859e902b1f7ad41fc280dfeb9b7756f7c994fc7e75474cfa7c69bc AS frontend
WORKDIR /frontend
COPY --chown=vp:vp tools/cli-playground/frontend/ ./
RUN vp install --frozen-lockfile && vp build --outDir /frontend/dist

FROM ghcr.io/astral-sh/uv:0.13.14@sha256:c27ad011934a5ce853963fef628d402706dac38f6621bf9ccdae416e8fb225e8 AS uv
FROM python:3.15-slim@sha256:b70a7fb3e60ceaf202ec9643be7d05cfddd334840ec58c54cda64242d743e41d AS python
COPY --from=uv /uv /usr/local/bin/uv
WORKDIR /app
COPY pyproject.toml uv.lock .python-version ./
COPY packages/boxie/ packages/boxie/
COPY tools/cli-playground/ tools/cli-playground/
RUN uv sync --frozen --package cli-playground --package boxie-test-support --no-dev --no-python-downloads

FROM python:3.15-slim@sha256:b70a7fb3e60ceaf202ec9643be7d05cfddd334840ec58c54cda64242d743e41d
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
