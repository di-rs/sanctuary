# Sanctuary documentation site

Astro publishes the command reference, the CLI harness walkthrough and a short
guide to the workspace and Boxie. The site reads the root README’s generated
command table at build time. Each command page renders its package README and
keeps links to fixtures and implementation files attached to the source revision.

## Run locally

From the repository root, use Node 26 and the pnpm version pinned in `package.json`.

```sh
cd tools/docs-site
pnpm install --frozen-lockfile
pnpm check
pnpm build
pnpm preview
```

Open the URL printed by the preview server. Use `pnpm dev` for the development
server. Rebuild after refreshing the command index with `uv run --locked sdev
index` from the repository root.

## Vercel settings

Import the repository with the **Astro** preset. Set the **Root Directory** to
`tools/docs-site` and enable **Include source files outside of the Root Directory
in the Build Step**. The build reads the root command index, package READMEs,
the roadmap and an echo fixture from the same commit. Disable **Skip unaffected projects** if enabled, so
changes to command manuals outside the JavaScript package graph trigger a build.

Select Node 26.x and enable Corepack package-manager selection with
`ENABLE_EXPERIMENTAL_COREPACK=1` in the build environment. The project pins pnpm
in `package.json`. [vercel.json](vercel.json) selects the frozen installation,
build command and `dist/` output. Source links in Vercel previews use the
deployment’s Git commit. All rendered pages and assets can also be served from
`dist/` by a static HTTP server. The site requires no Boxie credentials.

## Component source

Command examples use the React Code Block from shadcn/ui, the maintained
successor to Vercel AI Elements. The local adaptation retains the root, title,
header and content slots and adds a copy control with keyboard and status
feedback. Other documentation content renders as static HTML. The upstream MIT
license accompanies the component.

[Code Block source](https://github.com/shadcn-ui/ui/blob/c666d3cf934de461faf5ebfb24717cf06ab3bbd5/apps/v4/registry/bases/base/ui/code-block.tsx)
· [AI Elements migration](https://ui.shadcn.com/docs/ai-elements)
· [Local component license](src/components/ui/LICENSE)
