import assert from "node:assert/strict"
import test from "node:test"
import { read, renderPage } from "../src/lib/repository.ts"
import { GET, getStaticPaths } from "../src/pages/measurements/[file].csv.ts"

test("the measurement report serves every CSV with the original bytes", async () => {
  const html = renderPage("docs/cli-measurements.md")
  for (const section of ["workload-timings", "executable-sizes"]) {
    assert.ok(html.includes(`<h3 id="${section}">`), section)
  }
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

test("workloads and sizes are addressable sections", () => {
  const html = renderPage("docs/cli-measurements.md")
  for (const id of ["workload-timings", "executable-sizes"]) {
    assert.ok(html.includes(`<h3 id="${id}">`))
  }
})
