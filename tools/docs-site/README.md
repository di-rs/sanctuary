# Sanctuary documentation site

[The site](https://sanctuary-docs.vercel.app/) explains durable shell sandboxing with
Boxie and Shish. It has six sections: Start, Boxie, Shish, Commands, Building CLIs
and Project.

| Kind of page | Where it comes from |
| --- | --- |
| Home, Start, the Boxie and Shish overviews, Architecture | Designed pages in [src/pages](src/pages/) with diagrams from [src/components/visual](src/components/visual/). They read commands, limits and counts from the repository at build time. |
| Reference pages for Boxie, Shish and the project | Markdown beside the code, listed in [src/lib/documents.ts](src/lib/documents.ts). |
| Command manuals | Each command's README, found through the [generated command index](../../README.md#commands). |
| Building CLIs guides | The walkthroughs in [src/pages](src/pages/), which read the `cut` test and benchmark catalogs, playground CSV fixture, published timings and GitHub ruleset. |
| Measurements | [docs/cli-measurements.md](../../docs/cli-measurements.md), with a chart drawn from the CSV files in [docs/measurements](../../docs/measurements/). |

To publish another Markdown file, add it to `documents.ts` and to a menu in
[src/lib/navigation.ts](src/lib/navigation.ts). Links between published files
become links between pages. The build fails when a page links to a page or
section that does not exist.

When an input changes, verify the illustrated results against the command
and update the affected page. Add new build inputs to the path filters in
[the site workflow](../../.github/workflows/docs-site.yml).

To correct a manual or a reference page, edit its Markdown source. Every such
page links to it at the bottom.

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

## Deploy from GitHub

Vercel builds `di-rs/sanctuary` when a change lands on `master`. The
`sanctuary-docs` project uses the Astro preset, Node 26.x and the root
directory `tools/docs-site`. Keep **Include source files outside of the Root
Directory in the Build Step** enabled and **Skip unaffected projects** off.
Manuals, test cases and measurements can change outside the frontend package.
Automatic preview deployments are disabled.

[vercel.json](vercel.json) runs [vercel-install.sh](vercel-install.sh) with
Node and uv. The script selects the pnpm version pinned in `package.json`,
runs the [dependency audit](../../docs/dependency-updates.md#verify-python-and-frontend-audits-before-release)
on that revision and installs from the frozen lockfile. The build runs the
production tests before Vercel publishes `dist/`. The project needs no
Boxie credentials.

After a merge, match the production deployment’s commit to GitHub. Open
[the TOML walkthrough](https://sanctuary-docs.vercel.app/testing/) and follow
its catalog link. Vercel supplies `VERCEL_GIT_COMMIT_SHA` so that link should
open the same revision. Check a [manual](https://sanctuary-docs.vercel.app/commands/cut/)
and a CSV download under [Measurements](https://sanctuary-docs.vercel.app/measurements/).

If publication fails, inspect the install and build logs for the failed commit.
Retry a transient failure from that deployment. For a source error, merge a
fix to trigger a new build. To reproduce the source links from a clean checkout
of the revision, run this command in `tools/docs-site` after the local install.

```sh
GITHUB_SHA=$(git rev-parse HEAD) pnpm build
```

## Component source

Command examples use the React Code Block from shadcn/ui, the maintained
successor to Vercel AI Elements. The local adaptation retains the root, title,
header and content slots and adds a copy control with keyboard and status
feedback. Astro renders the articles as static HTML. The upstream MIT
license accompanies the component.

[Code Block source](https://github.com/shadcn-ui/ui/blob/c666d3cf934de461faf5ebfb24717cf06ab3bbd5/apps/v4/registry/bases/base/ui/code-block.tsx)
· [AI Elements migration](https://ui.shadcn.com/docs/ai-elements)
· [Local component license](src/components/ui/LICENSE)
