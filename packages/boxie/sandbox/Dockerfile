# Match the Ubuntu 24.04 GitHub runner that builds the native Linux binaries.
FROM ubuntu:24.04@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
RUN apt-get update && apt-get install -y --no-install-recommends \
    bash coreutils findutils grep sed gawk less libgcc-s1 \
    && rm -rf /var/lib/apt/lists/*
COPY packages/boxie/sandbox/fixtures/ /opt/fixtures/
COPY packages/boxie/sandbox/shell.sh packages/boxie/sandbox/artifact-builtins.bash /opt/boxie/
RUN chmod 0555 /opt/boxie/shell.sh
USER 65534:65534
WORKDIR /workspace
ENTRYPOINT ["/opt/boxie/shell.sh"]
