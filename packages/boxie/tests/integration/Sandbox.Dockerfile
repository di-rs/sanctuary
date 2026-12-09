# Generic Boxie fixture: no cli-playground code, fixtures or entrypoint.
FROM ubuntu:24.04@sha256:562111b88caa79c71391c0c4d3c2114a7d5c35915c20561fd893cb1e07929e6b
USER 65534:65534
WORKDIR /workspace
CMD ["/bin/sh"]
