import assert from "node:assert/strict"
import test from "node:test"
import { parse } from "smol-toml"
import { cutSuite, cutTimings } from "../src/lib/cut-bench.ts"
import { read } from "../src/lib/repository.ts"

test("the cut charts pair each published workload with its own build and reference", () => {
  const charts = [cutTimings("select-fields"), cutTimings("select-bytes")]
  const { cases } = parse(read(cutSuite))
  assert.ok(Array.isArray(cases))
  const names = cases.map(entry => {
    assert.ok(typeof entry === "object" && "name" in entry)
    return entry.name
  })
  for (const chart of charts) assert.ok(names.includes(chart.workload))
  assert.deepEqual(
    charts.flatMap(chart => chart.comparisons.map(pair => [
      pair.runs, ...pair.programs.map(program => [program.name, program.median.toFixed(3)]),
    ])),
    [
      [20, ["Sanctuary", "24.001"], ["macOS cut", "76.141"]],
      [10, ["Sanctuary", "33.826"], ["GNU cut", "18.213"]],
      [20, ["Sanctuary", "20.226"], ["macOS cut", "173.072"]],
      [10, ["Sanctuary", "21.436"], ["GNU cut", "6.465"]],
    ],
  )
  for (const chart of charts) {
    for (const pair of chart.comparisons) {
      for (const program of pair.programs) {
        assert.equal(program.samples.length, pair.runs)
        assert.ok(program.samples.every(sample => sample > 0 && sample <= chart.limit))
      }
    }
  }
})
