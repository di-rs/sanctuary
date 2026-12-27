import { documents } from "../lib/documents"
import { locate, sections } from "../lib/navigation"
import { commands, renderDocument } from "../lib/repository"

const designed = [
  ["Start", "/start/", "Run a script, crash the supervisor under it and collect the result."],
  ["Boxie", "/boxie/", "The sandbox service that keeps scripts and terminals running."],
  ["Shish", "/shish/", "The Rust shell that runs the scripts."],
  ["Commands", "/commands/", "Manuals for every command."],
  ["Sanctuary architecture", "/architecture/", "How Boxie, Shish, the commands and the playground fit together."],
  ["A passing test was wrong", "/harness/", "How a verification agent caught a bad assumption in tail."],
  ["Inside a TOML case", "/testing/", "Follow a cut test from TOML to Rust."],
  ["Toolchain", "/tools/", "The sdev launcher and the tools behind a CLI change."],
  ["Checks and CI", "/tools/checks/", "What the checks require of a command package."],
  ["Benchmarks", "/tools/bench/", "Benchmark a change against a baseline."],
  ["Preview and record", "/tools/record/", "Preview a command in the browser and record a demo."],
  ["Measurements", "/measurements/", "Timings and executable sizes compared with reference implementations."],
  ["Command roadmap", "/roadmap/", "Candidate commands and priorities."],
] as const

export function GET() {
  const label = (url: string) => locate(url).section?.label ?? "Sanctuary"
  const entries = [
    ...designed.map(([title, url, text]) => ({ title, url, section: label(url), text, headings: [] as [string, string][] })),
    ...documents.map(({ file, route }) => {
      const page = renderDocument(file)
      return { title: page.title, url: route, section: label(route), text: page.summary.slice(0, 160), headings: page.headings.map(({ id, text }) => [id, text]) }
    }),
    ...commands.map(({ name, purpose }) => ({ title: name, url: `/commands/${name}/`, section: "Commands", text: purpose, headings: [] })),
  ]
  if (sections.length === 0) throw new Error("No sections")
  return new Response(JSON.stringify(entries), { headers: { "Content-Type": "application/json" } })
}
