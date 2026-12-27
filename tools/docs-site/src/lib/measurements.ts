import { measurementFiles, read } from "./repository.ts"

export interface Comparison {
  command: string
  workload: string
  against: string
  file: string
  candidate: number
  reference: number
  ratio: number
}

function median(values: number[]) {
  const sorted = values.toSorted((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? (sorted[middle] ?? 0) : ((sorted[middle - 1] ?? 0) + (sorted[middle] ?? 0)) / 2
}

/** Median wall time of each Sanctuary command next to its reference, from the published samples. */
export function comparisons(): Comparison[] {
  const latest = new Map<string, Comparison>()
  for (const file of measurementFiles) {
    const [header = "", ...lines] = read(`docs/measurements/${file}`).trim().split("\n")
    const columns = header.split(",")
    const at = (name: string) => columns.indexOf(name)
    const samples = columns.flatMap((name, index) => (name.startsWith("wall_ns_") ? [index] : []))
    if (at("role") < 0 || at("command") < 0 || at("workload") < 0 || !samples.length) continue
    const timings = new Map<string, Record<string, number>>()
    for (const line of lines) {
      const cells = line.split(",")
      const against = at("comparison") < 0 ? "reference" : (cells[at("comparison")] ?? "")
      const key = [cells[at("command")], cells[at("workload")], against].join("\t")
      const values = samples.map((index) => Number(cells[index])).filter((value) => value > 0)
      if (values.length) timings.set(key, { ...timings.get(key), [cells[at("role")] ?? ""]: median(values) })
    }
    for (const [key, { candidate, reference }] of timings) {
      const [command = "", workload = "", against = ""] = key.split("\t")
      if (candidate && reference) latest.set(key, { command, workload, against, file, candidate, reference, ratio: candidate / reference })
    }
  }
  return [...latest.values()].sort((a, b) => a.ratio - b.ratio)
}
