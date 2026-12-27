import assert from "node:assert/strict"
import test from "node:test"
import { documents } from "../src/lib/documents.ts"
import { comparisons } from "../src/lib/measurements.ts"
import { locate, sections } from "../src/lib/navigation.ts"
import { commands, renderDocument, renderPage, tableUnder } from "../src/lib/repository.ts"

test("each generated command has one readable, uniquely routed manual", () => {
  assert.ok(commands.length > 0)
  assert.equal(new Set(commands.map((command) => command.name)).size, commands.length)
  for (const command of commands) {
    const html = renderPage(command.file)
    assert.equal(html.match(/<h1 /gu)?.length, 1, command.file)
    assert.doesNotMatch(html, /&lt;!-- cli-example --&gt;/u)
    assert.match(html, /<pre[ >]/u, command.file)
  }
})

test("links to the directory stay local and package fixtures point to the source repository", () => {
  const cat = commands.find((command) => command.name === "cat")
  assert.ok(cat)
  const html = renderPage(cat.file)
  assert.match(html, /href="\/commands\/"/u)
  assert.match(html, /href="https:\/\/github\.com\/di-rs\/sanctuary\/blob\/[^"]+\/buildins\/cat\/tests\/cases\.toml"/u)
  assert.match(renderPage("docs/cli-roadmap.md"), /href="\/commands\/"/u)
})

test("every published document has a title, a summary and a place in the navigation", () => {
  assert.equal(new Set(documents.map(({ route }) => route)).size, documents.length)
  for (const { file, route } of documents) {
    const page = renderDocument(file)
    assert.ok(page.title, file)
    assert.ok(page.summary, file)
    assert.ok(locate(route).section, route)
  }
})

test("links between published documents stay on the site", () => {
  const html = renderDocument("packages/boxie/docs/run-a-script.md").html
  assert.match(html, /href="\/boxie\/execution\/#noninteractive-job-recovery"/u)
  assert.match(html, /href="\/commands\/shish\/"/u)
  assert.match(renderDocument("packages/shish/docs/compatibility.md").html, /href="\/shish\/gaps\/#/u)
})

test("code is highlighted and diagrams are left for the browser to draw", () => {
  const page = renderDocument("packages/boxie/docs/architecture.md")
  assert.ok(page.diagrams)
  assert.match(page.html, /<pre class="mermaid">flowchart/u)
  assert.match(renderDocument("packages/boxie/docs/run-a-script.md").html, /<pre class="shiki/u)
})

test("each section opens on one of its own pages", () => {
  for (const section of sections) assert.equal(locate(section.href).section?.id, section.id, section.href)
  assert.equal(locate("/commands/cut/").section?.id, "commands")
  assert.equal(locate("/commands/shish/").section?.id, "shish")
})

test("designed pages read their limits and timings from the repository", () => {
  assert.ok(tableUnder("packages/boxie/docs/execution.md", "Isolation and lifetime").some(([name]) => name === "CPU"))
  assert.throws(() => tableUnder("packages/boxie/docs/execution.md", "No such heading"))
  const timings = comparisons()
  assert.ok(timings.length > 100)
  for (const { ratio } of timings) assert.ok(ratio > 0 && Number.isFinite(ratio))
})
