# Generic Boxie fixture: no cli-playground code, fixtures or entrypoint.
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09
USER 65534:65534
WORKDIR /workspace
CMD ["/bin/sh"]
