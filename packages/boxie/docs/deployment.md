# Deploy Boxie

The [infrastructure guide](../../../infra/README.md) covers starting Boxie on a
laptop, in CI and on a server, and publishing a release. All three use one
[Compose file](../../../infra/compose.yml).

The supervisor owns Docker and the gVisor sandbox data directory. The API owns
consumer authentication. Each has its own Temporal client certificate and
receives its database credential and Temporal address through private files.

## Configure a disposable native Linux host

The native suite requires Linux amd64, Docker Compose and a registered `runsc` runtime. **Boxie lifecycle integration** in GitHub Actions prepares a disposable runner. Its workflow-dispatch run exercises a native sandbox, lifecycle recovery and cleanup. **Sanctuary browser integration** also checks the Playground against Boxie. [Boxie tests](../../../.github/workflows/boxie-lifecycle.yml) · [Browser integration](../../../.github/workflows/sanctuary-lifecycle.yml)
