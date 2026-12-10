import assert from "node:assert/strict"
import test from "node:test"
import { commands, renderPage } from "../src/lib/repository.ts"

test("each generated command has one readable, uniquely routed manual", () => {
  assert.ok(commands.length > 0)
  assert.equal(new Set(commands.map((command) => command.name)).size, commands.length)
  for (const command of commands) {
    const html = renderPage(command.file)
    assert.equal(html.match(/<h1 /gu)?.length, 1, command.file)
    assert.doesNotMatch(html, /&lt;!-- cli-example --&gt;/u)
    assert.match(html, /<pre><code/u, command.file)
  }
})

test("links to the directory stay local and package fixtures point to the source repository", () => {
  const cat = commands.find((command) => command.name === "catr")
  assert.ok(cat)
  const html = renderPage(cat.file)
  assert.match(html, /href="\/commands\/"/u)
  assert.match(html, /href="https:\/\/github\.com\/di-rs\/sanctuary\/blob\/[^"]+\/buildins\/catr\/tests\/cases\.toml"/u)
  assert.match(renderPage("docs/cli-roadmap.md"), /href="\/commands\/"/u)
})
