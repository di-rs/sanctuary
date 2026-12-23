# Maintain dependencies

GitHub Dependabot opens weekly update pull requests using
[the repository configuration](../.github/dependabot.yml). Review each diff and
its CI results before merging. Merging image updates changes the committed
deployment inputs; a server applies changes under `infra/`, including database
migrations, within minutes of the merge. See [releases](../infra/README.md#publish-a-release).

## Automated coverage

| Dependencies | Source | Update grouping |
| --- | --- | --- |
| Rust crates | Cargo workspace manifests and lockfile | Minor/patch updates together; majors separate |
| Python packages | uv workspace manifests and lockfile | Minor/patch updates together; majors separate |
| JavaScript packages | Playground and documentation site manifests and pnpm lockfiles | Minor/patch updates together, majors separate |
| GitHub Actions | Workflow action references | Individual updates |
| Container images | Listed Dockerfile and Compose directories | Group application images and review production Compose updates separately |
| Rust toolchain | `rust-toolchain.toml` | One open toolchain PR at a time |

## Review related updates together

Keep Temporal Server and its schema tools on the same version in both the
production and native test stacks. When Dependabot opens separate PRs, merge
the schema tools first, refresh the server branches and check startup before
releasing the pair. Even a minor server update can require a newer visibility
schema. Record the migration, existing-data checks and recovery plan in the
[PR risk assessment](../.github/pull_request_template.md#risk-assessment).

Both JavaScript projects use `typescript` for their framework checker and
`typescript-native` for a separate compiler check. When reviewing a major
update, run `pnpm check` in each affected directory. If Astro or Svelte still
requires the older compiler API, update the native alias independently.
For Vite Plus updates, match the playground’s `vite` alias in
[package.json](../tools/cli-playground/frontend/package.json) and
[pnpm-workspace.yaml](../tools/cli-playground/frontend/pnpm-workspace.yaml)
to the core version required by Vite Plus. Regenerate the lockfile and run
`pnpm build` as well as the checks.

## Maintain image pins

Check migration requirements before releasing a major image upgrade.
Keep upstream image versions beside their immutable digests as
`image:version@sha256:digest`. Compose files and Dockerfiles own those pins;
integration tests read them directly. Local image defaults and operator-selected
application images are not upstream dependencies.

When adding a Dockerfile or a Compose service with an upstream image, add its
directory to the corresponding Dependabot entry. GitHub's native managers support
the repository's `*.Dockerfile` and `compose.*.yml` filenames. Review the job logs
under **Insights → Dependency graph → Dependabot** after configuration changes;
they show discovery, registry, and lockfile-generation failures. See
[GitHub's supported ecosystems](https://docs.github.com/en/code-security/reference/supply-chain-security/supported-ecosystems-and-repositories).

## Pins that need manual updates

Dependabot coverage does not include arbitrary version strings or download
checksums. Update these deliberately:

- Release downloads in workflows, including actionlint and lychee: update the URL
  and SHA-256 together and verify the downloaded archive.
- Tools selected through workflow inputs or environment variables, including uv,
  Gitleaks, and tools installed by `taiki-e/install-action`; minimum tool
  versions in workspace/hook configuration; Python and Node version files; and
  Temporal test-server pins. A package or Action update does not update these pins.
- Host packages and copied skill sources, using their owning maintenance process.

Dependency alerts and security updates remain GitHub features. The scheduled
[maintenance workflow](../.github/workflows/maintenance.yml) also runs Rust
vulnerability and license checks. Neither replaces reviewing dependency PRs.

## Verify Python and frontend audits before release

For a manual release that ships Python or frontend dependencies, run the applicable
dependency audits from the Actions tab and match each run's commit SHA to the
release source. Open the job summary and require a **Clean** result. **Affected**
means the scanner reported a known advisory. **Incomplete** means the scanner
failed or the report's package coverage could not be verified. Hold the release
for either result, or when the applicable audit was skipped or is missing. Fix
affected dependencies or retry an incomplete audit after resolving its reported
cause. The release operator checks this evidence before starting the release.
[Python dependency audit](../.github/workflows/python-audit.yml) ·
[Frontend dependency audit](../.github/workflows/frontend-audit.yml)

The Python audit covers locked third-party packages across workspace groups and
extras whose environment markers apply to the Ubuntu runner. The frontend audit
reports a separate result for the Playground and the documentation site. Each
job checks its project's pnpm lockfile, including the package manager and
development dependencies. For a Playground release, check `tools/cli-playground/frontend`.

The [documentation site](../tools/docs-site/README.md) deploys automatically
from `master`. Its [install step](../tools/docs-site/vercel-install.sh) runs
the same audit against the exact checkout before installing site dependencies.
Vercel stops the build unless the result is **Clean**. Check the build log
for the commit and package count. To investigate a failure, run the frontend
workflow on that revision and inspect the `tools/docs-site` job.
