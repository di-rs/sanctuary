import assert from "node:assert/strict"
import test from "node:test"
import { read, renderPage } from "../src/lib/repository.ts"
import { GET, getStaticPaths } from "../src/pages/measurements/[file].csv.ts"

test("the measurement report serves every CSV with the original bytes", async () => {
  const html = renderPage("docs/cli-measurements.md")
  for (const section of ["workload-timings", "executable-sizes"]) {
    assert.ok(html.includes(`<h3 id="${section}">`), section)
  }
  assert.ok(html.includes('href="/measurements/linux-tail/"'))
  assert.ok(renderPage("docs/linux-tail-method.md").includes('href="/measurements/#linux-arm64-tail-measurements"'))
  const links = [...html.matchAll(/href="(\/measurements\/[^"]+\.csv)" download=""/gu)].map((match) => match[1])
  const paths = getStaticPaths()
  assert.ok(paths.length > 0)
  assert.deepEqual(links.toSorted(), paths.map(({ props }) => `/measurements/${props.file}`).toSorted())
  for (const page of paths) {
    const response = GET(page)
    assert.equal(response.headers.get("content-type"), "text/csv; charset=utf-8")
    assert.equal(await response.text(), read(`docs/measurements/${page.props.file}`))
  }
})

test("the size summary matches the two development-build series", () => {
  const smaller = new Set<string>()
  for (const series of ["macos-arm64", "macos-arm64-additional"]) {
    const pairs = new Map<string, { candidate?: number, reference?: number }>()
    const [header, ...records] = read(`docs/measurements/2026-12-09-${series}.csv`).trim().split("\n")
    assert.ok(header)
    assert.equal(header.split(",").slice(0, 6).join(","), "command,workload,comparison,role,executable,bytes")
    for (const record of records) {
      const [command, workload, comparison, role, , size] = record.split(",", 6)
      assert.ok(command && workload && comparison && size)
      assert.ok(role === "candidate" || role === "reference")
      const key = [command, workload, comparison].join(",")
      const pair = pairs.get(key) ?? {}
      pair[role] = Number(size)
      pairs.set(key, pair)
      if (pair.candidate !== undefined && pair.reference !== undefined && pair.candidate < pair.reference) {
        smaller.add(command)
      }
    }
  }
  const names = new Intl.ListFormat("en").format([...smaller].sort().map((name) => `\`${name}\``))
  assert.ok(read("docs/cli-measurements.md").includes(`In those two series, the smaller Sanctuary executables were ${names}.`))
})
