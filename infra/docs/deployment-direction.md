# Deployment review and hosting plan

Publish the static CLI documentation on Vercel first. A reader should be able
to inspect a command and its test evidence while the Playground is offline.
Reserve the Linux host for work that needs it, especially real terminals,
process limits and isolated native executables.

## What goes live through each path

| Surface | Release path | How to tell it worked |
| --- | --- | --- |
| Documentation | Import `tools/docs-site` into a Vercel project. Select `master` for production and allow build-time access to files outside the project root so Astro can read the command index and package docs. Publish the static `dist/` output. | Open a release preview and navigate directly to a command page. Check its example and links. Verify the docs still work without contacting the Playground. |
| Production Playground | **Deploy Playground** on `master` builds the trusted gateway image and CLI bundle. It records their digests and desired revision in private R2. The enrolled host polls R2, applies the release and records its applied revision. | Check the applied manifest in `/var/lib/sanctuary/applied/` and start a fresh terminal on the production hostname. A successful publisher run only verifies the R2 write. |
| Playground PR preview | The default-branch controller selects an eligible same-repository PR, stages a bundle, and rechecks the digest and PR head before publication. The host pairs the candidate CLIs with the production gateway image. | Open **Sanctuary / Playground** on the PR commit. The controller posts this status after the public gateway reports the expected PR and SHA. A frontend-only change needs a separate UI test. |
| Private runtime and dependencies | **Deploy Boxie** publishes its API, supervisor and sandbox images. **Deploy Sanctuary services** selects PostgreSQL, Temporal, observability or edge individually. Cloudflare Tunnel and Caddy handle browser ingress. | Check host reconciliation and database migrations first, then verify a Boxie-backed job and a fresh terminal. Test the operator dashboards using the configured Access identity. |

[Release operations](releases.md) · [Astro on Vercel](https://docs.astro.build/en/guides/deploy/vercel/) · [Vercel monorepo settings](https://vercel.com/docs/monorepos/monorepo-faq)

## Restore the interactive service

On December 9, 2026, the preview controller at `9129ca6a` failed in
`infra.control.publish list` because its Cloudflare account ID was empty. The
bucket and publisher credential settings were also empty. The build jobs were
skipped. A working public preview has yet to be demonstrated for this revision.
[Preview workflow run](https://github.com/di-rs/sanctuary/actions/runs/48410837664/job/148685659851)

1. While the host is retired, pause **Playground PR previews** in GitHub Actions
   to stop its scheduled and event-driven reconciliations. Keep package tests and
   static documentation builds available. [GitHub workflow controls](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/disable-and-enable-workflows)
2. When interactive demos are needed again, choose an empty installation or a
   recovery from retained state. For a recovery, fence the former owner and
   restore a matching database backup, artifact files and installation
   identity. An encrypted SQL dump alone cannot reconstruct the files. Measure
   the recovery point and elapsed time on an isolated replacement before cutover.
   [Restore procedure](releases.md#backups-and-recovery)
3. Enroll the host, configure the `sanctuary-delivery` environment and the
   repository's `PREVIEW_ZONE`, then publish PostgreSQL, Temporal, observability,
   Boxie, Playground and edge in setup order. Verify a new session, backup and
   external health check. Re-enable the preview controller and dispatch it for
   one eligible PR. Check the served commit and retire the preview.
   [First deployment](setup.md) · [Native deployment check](../../.github/workflows/sanctuary-infra-check.yml)

## When to move documentation

Vercel can serve the static build without an application server. A shared-host
deployment would put documentation behind the same machine and tunnel as the
runtime. Consider that move once the host has a service owner, a successful
fresh-host recovery drill, and a measured cost or operating requirement that
justifies coupling their availability.

For that migration, publish the same versioned static output from the protected
branch. Stage it in a read-only release directory, use a dedicated Caddy
hostname, and switch the active release only after a deep link and asset check.
Keep the previous release available for rollback and test the new hostname
before switching DNS. Documentation needs no PostgreSQL database, Boxie key,
sandbox quota or Docker socket. Keep delivery and backup buckets private.
