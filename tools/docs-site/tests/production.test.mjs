import assert from "node:assert/strict"
import { existsSync, readFileSync, statSync } from "node:fs"
import { resolve } from "node:path"
import test from "node:test"
import { renderToStaticMarkup } from "react-dom/server"
import { documents } from "../src/lib/documents.ts"
import { sections } from "../src/lib/navigation.ts"
import { commands, homeExample, renderPage, repositoryFile } from "../src/lib/repository.ts"

const dist = resolve("dist")
const page = (route) => readFileSync(resolve(dist, route, "index.html"), "utf8")
const designed = ["", "start", "boxie", "shish", "architecture", "commands", "measurements", "roadmap", "measurements/linux-tail"]
const guides = ["harness", "testing", "tools", "tools/bench", "tools/checks", "tools/record"]
const routes = [...designed, ...guides, ...documents.map(({ route }) => route.slice(1, -1)), ...commands.map(({ name }) => `commands/${name}`)]

test("every section and every page in its menu is published and reachable from the home page", () => {
  const home = page(".")
  for (const { href, groups } of sections) {
    assert.ok(home.includes(`href="${href}"`), href)
    for (const { href: link } of groups.flatMap(({ links }) => links)) {
      assert.ok(existsSync(resolve(dist, `.${link}`, "index.html")), link)
      assert.ok(page(`.${href}`).includes(`href="${link}"`), `${href} → ${link}`)
    }
  }
})

test("links between pages of the site resolve, including their sections", () => {
  const broken = []
  for (const route of routes) {
    const html = page(route)
    for (const [, path, , id] of html.matchAll(/href="(\/[^"#?]*)?(#([^"]+))?"/gu)) {
      if (path?.startsWith("/_astro/") || path?.endsWith(".csv") || path?.endsWith(".json")) continue
      const file = path ? resolve(dist, `.${path}`, "index.html") : undefined
      if (file && !existsSync(file)) broken.push(`${route}: ${path}`)
      if (id) {
        const target = file && existsSync(file) ? readFileSync(file, "utf8") : file ? "" : html
        if (!target.includes(`id="${decodeURIComponent(id)}"`)) broken.push(`${route}: ${path ?? ""}#${id}`)
      }
    }
  }
  assert.deepEqual(broken, [])
})

test("the home page tells the crash story without scripts", () => {
  const home = page(".")
  for (const text of ["sdev boxie run steps.sh --detach", "sdev boxie restart --crash", "finished 30 steps", "Does not survive"]) assert.ok(home.includes(text), text)
})

test("the start page repeats the walkthrough's own commands", () => {
  const start = page("start")
  const guide = page("boxie/run-a-script")
  for (const command of ["sdev boxie up", "sdev boxie run steps.sh --key first-run --detach", "sdev boxie restart --crash", "sdev boxie wait JOB_ID --files result"]) {
    assert.ok(start.includes(command), command)
    assert.ok(guide.replace(/<[^>]+>/gu, "").includes(command), command)
  }
})

test("the architecture page keeps its diagram, its parts and its source reachable", () => {
  const guide = page("architecture")
  assert.ok(guide.includes("<svg"))
  for (const href of ["/boxie/api/", "/boxie/execution/", "/boxie/temporal/", "/boxie/database/", "/shish/", "/commands/", repositoryFile("docs/architecture.md")]) assert.ok(guide.includes(`href="${href}"`), href)
})

test("the published directory links to every rendered command manual", () => {
  const directory = page("commands")
  for (const { name, file } of commands) {
    assert.ok(directory.includes(`href="/commands/${name}/"`), name)
    const heading = renderPage(file).match(/<h1\b[^>]*>.*?<\/h1>/u)?.[0]
    assert.ok(heading, file)
    assert.ok(page(`commands/${name}`).includes(heading), name)
  }
})

test("search covers every command and document", () => {
  const entries = JSON.parse(readFileSync(resolve(dist, "search.json"), "utf8"))
  const urls = new Set(entries.map(({ url }) => url))
  for (const { name } of commands) assert.ok(urls.has(`/commands/${name}/`), name)
  for (const { route } of documents) assert.ok(urls.has(route), route)
  for (const { url } of entries) assert.ok(existsSync(resolve(dist, `.${url}`, "index.html")), url)
})

test("the measurements page draws the published timings and offers the samples", () => {
  const html = page("measurements")
  assert.ok((html.match(/<circle /gu)?.length ?? 0) > 100)
  assert.match(html, /href="\/measurements\/[^"]+\.csv" download/u)
})

test("the agent workflow ships the interactive command example and its client bundles", () => {
  const island = page("harness").match(/<astro-island\b[^>]*>/u)?.[0]
  assert.ok(island, "missing interactive command example")
  for (const attribute of ["component-url", "renderer-url"]) {
    const asset = island.match(new RegExp(` ${attribute}="(/[^"]+)"`, "u"))?.[1]
    assert.ok(asset, attribute)
    assert.ok(statSync(resolve(dist, `.${asset}`)).size > 0, asset)
  }
  assert.ok(page("harness").includes('id="try-echo"'))
  assert.ok(page("harness").includes(`${renderToStaticMarkup(homeExample().command)}</code>`))
})

test("the workflow connects the tail regression, cut recipe and benchmark", () => {
  assert.ok(page("harness").includes("default_stdin"))
  assert.ok(page("testing").includes("tsv_b8"))
  assert.ok(page("testing").includes("tsv_b1_8"))
  assert.ok(page("tools").includes("select-fields"))
  assert.ok(page(".").includes('href="/testing/#recipe"'))
  assert.ok(page("testing").includes('id="recipe"'))
})

test("all guide examples ship with the static page before the tab script runs", () => {
  const examples = {
    testing: ["--test catalog tsv_b8", "--test catalog rejects_positions_zero", "--test cli tsv_b1_8", "native_required"],
    "tools/bench": ["24.001 ms", "173.072 ms", "--baseline"],
    "tools/checks": ["buildins/cut/src/lib.rs", "buildins/cut/README.md", "cli_check/command.py"],
    "tools/record": ["cut --fields 2", "cut --bytes 1-4", "sdev record cut fields bytes"],
  }
  for (const [route, snippets] of Object.entries(examples)) {
    const html = page(route)
    assert.ok(html.includes('role="tablist"'), route)
    for (const text of snippets) assert.ok(html.includes(text), text)
  }
})
