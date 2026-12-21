import assert from "node:assert/strict"
import { readFileSync, statSync } from "node:fs"
import { resolve } from "node:path"
import test from "node:test"
import { renderToStaticMarkup } from "react-dom/server"
import { commands, homeExample, renderPage, repositoryFile } from "../src/lib/repository.ts"

const dist = resolve("dist")
const page = (route) => readFileSync(resolve(dist, route, "index.html"), "utf8")

test("the main navigation keeps the architecture guide and its source reachable", () => {
  const nav = page(".").match(/<nav\b[^>]*>(.*?)<\/nav>/su)?.[1]
  assert.ok(nav?.includes('href="/architecture/"'))
  const guide = page("architecture")
  assert.ok(guide.includes("<h1>Sanctuary architecture</h1>"))
  assert.ok(guide.includes('href="/boxie/"'))
  assert.ok(guide.includes(`href="${repositoryFile("docs/architecture.md")}"`))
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

test("the homepage ships the interactive command example and its client bundles", () => {
  const island = page(".").match(/<astro-island\b[^>]*>/u)?.[0]
  assert.ok(island, "missing interactive command example")
  for (const attribute of ["component-url", "renderer-url"]) {
    const asset = island.match(new RegExp(` ${attribute}="(/[^"]+)"`, "u"))?.[1]
    assert.ok(asset, attribute)
    assert.ok(statSync(resolve(dist, `.${asset}`)).size > 0, asset)
  }
})

test("the setup link leads to the same runnable example as the homepage", () => {
  const home = page(".")
  const guide = page("harness")
  assert.ok(home.includes('href="/harness/#try-echo"'))
  assert.ok(guide.includes('id="try-echo"'))
  const command = renderToStaticMarkup(homeExample().command)
  for (const html of [home, guide]) {
    assert.ok(html.includes(`${command}</code>`))
  }
})

test("the workflow connects the tail regression, cut recipe and benchmark", () => {
  const chapters = ["harness", "testing", "tools"]
  for (const route of chapters) {
    assert.ok(page(".").includes(`href="/${route}/"`))
    assert.ok(page(route).includes('name="color-scheme" content="dark"'))
  }
  assert.ok(page("harness").includes("default_stdin"))
  assert.ok(page("testing").includes("tsv_b8"))
  assert.ok(page("testing").includes("tsv_b1_8"))
  assert.ok(page("tools").includes("select-fields"))
  assert.ok(page(".").includes('href="/testing/#recipe"'))
  assert.ok(page("testing").includes('id="recipe"'))
})

test("every guide is reachable and its section links resolve in the published HTML", () => {
  const routes = ["harness", "testing", "tools", "tools/bench", "tools/checks", "tools/record"]
  for (const route of routes) {
    const html = page(route)
    assert.ok(page(".").includes(`href="/${route}/"`), route)
    for (const target of routes) assert.ok(html.includes(`href="/${target}/"`), target)
    const sections = [...html.matchAll(/href="#([^"]+)"/gu)].map(match => match[1])
    assert.ok(sections.length > 1, route)
    for (const id of sections) assert.ok(html.includes(`id="${id}"`), `${route}#${id}`)
  }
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
