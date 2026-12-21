import { read } from "./repository.ts"

export const cutSuite = "buildins/cut/benches/cli-bench.toml"

const series = [
  { build: "Development build", reference: "macOS", file: "2026-12-09-macos-arm64.csv" },
  { build: "Locked workspace", reference: "GNU", file: "2026-12-09-locked-workspace.csv" },
]

export function cutTimings(workload: "select-fields" | "select-bytes") {
  const comparisons = series.map(({ build, reference, file }) => {
    const [header, ...records] = read(`docs/measurements/${file}`).trim().split(/\r?\n/u)
    if (!header?.startsWith("command,workload,comparison,role,")) throw new Error(`Unexpected columns in ${file}`)
    const columns = header.split(",")
    const start = columns.indexOf("wall_ns_1")
    if (start < 0) throw new Error(`Missing wall times in ${file}`)

    function measure(role: "candidate" | "reference") {
      const prefix = `cut,${workload},${reference},${role},`
      const matches = records.filter(record => record.startsWith(prefix))
      const row = matches[0]
      if (matches.length !== 1 || !row) throw new Error(`Expected one ${prefix} row in ${file}`)
      const times = row.split(",").slice(start).map(Number).sort((a, b) => a - b)
      const count = times.length
      if (count !== columns.length - start || times.some(ns => !Number.isSafeInteger(ns) || ns <= 0)) {
        throw new Error(`Invalid wall times for ${prefix} in ${file}`)
      }
      const lower = times[Math.floor((count - 1) / 2)]
      const upper = times[Math.floor(count / 2)]
      if (lower === undefined || upper === undefined) throw new Error(`No samples for ${prefix} in ${file}`)
      return {
        name: role === "candidate" ? "Sanctuary" : `${reference} cut`,
        samples: times.map(ns => ns / 1_000_000),
        median: (lower + upper) / 2_000_000,
      }
    }

    const candidate = measure("candidate")
    return { build, file, runs: candidate.samples.length, programs: [candidate, measure("reference")] }
  })
  const longest = Math.max(...comparisons.flatMap(pair => pair.programs.flatMap(program => program.samples)))
  const limit = Math.ceil(longest / 50) * 50
  return { workload, comparisons, limit }
}
