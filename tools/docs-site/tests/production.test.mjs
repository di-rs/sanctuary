import assert from "node:assert/strict"
import { readFileSync, statSync } from "node:fs"
import { resolve } from "node:path"
import test from "node:test"
import { commands } from "../src/lib/repository.ts"

const dist = resolve("dist")
const page = (route) => readFileSync(resolve(dist, route, "index.html"), "utf8")

test("the published directory links to every rendered command manual", () => {
  const directory = page("commands")
  for (const { name } of commands) {
    assert.ok(directory.includes(`href="/commands/${name}/"`), name)
    assert.match(page(`commands/${name}`), /<h1\b/u, name)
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
