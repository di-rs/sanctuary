# Sanctuary documentation site

The [Sanctuary documentation](https://sanctuary-docs.vercel.app/) brings together
the command manuals, test harness walkthrough, benchmark results and guides to
the workspace and Boxie. To correct a manual, edit the README in the command’s
package. Astro reads the [generated command index](../../README.md#commands)
and renders each linked README at build time.

## Run locally

From the repository root, use Node 26 and the pnpm version pinned in `package.json`.

```sh
cd tools/docs-site
pnpm install --frozen-lockfile
pnpm check
pnpm build
pnpm preview
```

Open the URL printed by the preview server and check the command under
**Commands**. Use `pnpm dev` for the development server. If you add, remove or
rename a command or change its description, run `uv run --locked sdev index`
from the repository root before rebuilding.

## Publish a static build

The Vercel project `sanctuary-docs` serves the contents of `dist/`. A merge
alone does not refresh the published copy. From a clean checkout of the
revision to publish, run the install and check steps above. Verify the
[documentation dependency audit](../../docs/dependency-updates.md#verify-python-and-frontend-audits-before-release)
for that revision. In `tools/docs-site`, build with the commit ID so readers
can follow source links to the same code as the manuals.

```sh
GITHUB_SHA=$(git rev-parse HEAD) pnpm build
```

Deploy the contents of `dist/` as the site root in Vercel. Check the
[first command](https://sanctuary-docs.vercel.app/harness/#try-echo),
[echo manual](https://sanctuary-docs.vercel.app/commands/echo/) and a CSV
download under [Measurements](https://sanctuary-docs.vercel.app/measurements/).
The site needs no Boxie credentials.

## Optional Git integration

Import the repository with the **Astro** preset. Set the **Root Directory** to
`tools/docs-site` and enable **Include source files outside of the Root Directory
in the Build Step**. The build reads the root command index, package READMEs,
the roadmap and an echo fixture from the same commit. Disable **Skip unaffected projects** if enabled, so
changes to command manuals outside the JavaScript package graph trigger a build.

Select Node 26.x and enable Corepack package-manager selection with
`ENABLE_EXPERIMENTAL_COREPACK=1` in the build environment. The project pins pnpm
in `package.json`. [vercel.json](vercel.json) selects the frozen installation,
build command and `dist/` output. Source links in Vercel previews use the
deployment’s Git commit.

## Component source

Command examples use the React Code Block from shadcn/ui, the maintained
successor to Vercel AI Elements. The local adaptation retains the root, title,
header and content slots and adds a copy control with keyboard and status
feedback. Other documentation content renders as static HTML. The upstream MIT
license accompanies the component.

[Code Block source](https://github.com/shadcn-ui/ui/blob/c666d3cf934de461faf5ebfb24717cf06ab3bbd5/apps/v4/registry/bases/base/ui/code-block.tsx)
· [AI Elements migration](https://ui.shadcn.com/docs/ai-elements)
· [Local component license](src/components/ui/LICENSE)
