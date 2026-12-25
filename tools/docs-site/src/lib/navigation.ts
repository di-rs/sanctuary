import { documents } from "./documents.ts"

export interface Link {
  label: string
  href: string
}

export interface Group {
  title: string
  links: Link[]
}

export interface Section {
  id: string
  label: string
  href: string
  summary: string
  groups: Group[]
}

const page = (route: string): Link => {
  const found = documents.find((document) => document.route === route)
  if (!found) throw new Error(`No document is published at ${route}`)
  return { label: found.label, href: route }
}

export const sections: Section[] = [
  {
    id: "start",
    label: "Start",
    href: "/start/",
    summary: "Run a script, crash the supervisor under it and collect the result.",
    groups: [],
  },
  {
    id: "boxie",
    label: "Boxie",
    href: "/boxie/",
    summary: "The sandbox service that keeps scripts and terminals running.",
    groups: [
      { title: "Use Boxie", links: [{ label: "Overview", href: "/boxie/" }, page("/boxie/run-a-script/"), page("/boxie/api/")] },
      { title: "How it works", links: [page("/boxie/architecture/"), page("/boxie/execution/"), page("/boxie/admission/"), page("/boxie/dispatch/"), page("/boxie/temporal/")] },
      { title: "Operate it", links: [page("/boxie/deployment/"), page("/boxie/configuration/"), page("/boxie/database/"), page("/boxie/observability/")] },
    ],
  },
  {
    id: "shish",
    label: "Shish",
    href: "/shish/",
    summary: "The Rust shell that runs the scripts.",
    groups: [
      { title: "Use Shish", links: [{ label: "Overview", href: "/shish/" }, { label: "Manual", href: "/commands/shish/" }] },
      { title: "What works", links: [page("/shish/compatibility/"), page("/shish/gaps/")] },
      { title: "Inside", links: [page("/shish/durability/"), page("/shish/architecture/"), page("/shish/testing/")] },
    ],
  },
  {
    id: "commands",
    label: "Commands",
    href: "/commands/",
    summary: "Manuals for the Rust versions of Unix utilities.",
    groups: [],
  },
  {
    id: "building",
    label: "Building CLIs",
    href: "/harness/",
    summary: "How agents write, check and measure a command.",
    groups: [
      { title: "The workflow", links: [{ label: "A passing test was wrong", href: "/harness/" }, { label: "Inside a TOML case", href: "/testing/" }, { label: "Toolchain", href: "/tools/" }] },
      { title: "Using the tools", links: [{ label: "Checks and CI", href: "/tools/checks/" }, { label: "Benchmarks", href: "/tools/bench/" }, { label: "Preview and record", href: "/tools/record/" }] },
      { title: "Results", links: [{ label: "Measurements", href: "/measurements/" }, { label: "Linux tail method", href: "/measurements/linux-tail/" }, { label: "Command roadmap", href: "/roadmap/" }] },
    ],
  },
  {
    id: "project",
    label: "Project",
    href: "/architecture/",
    summary: "How the parts fit together and how to work on them.",
    groups: [
      { title: "The system", links: [{ label: "Architecture", href: "/architecture/" }, page("/project/direction/"), page("/project/threat-model/")] },
      { title: "Contribute", links: [page("/project/local-development/"), page("/project/cli-development/"), page("/project/release-builds/"), page("/project/merge-policy/"), page("/project/dependency-updates/")] },
    ],
  },
]

const normal = (path: string) => path.replace(/\/?$/u, "/")

export function locate(pathname: string) {
  const path = normal(pathname)
  const section = sections.find((entry) => entry.href === path || entry.groups.some((group) => group.links.some((link) => link.href === path)))
    ?? (path.startsWith("/commands/") ? sections.find((entry) => entry.id === "commands") : undefined)
  const order = section?.groups.flatMap((group) => group.links) ?? []
  const index = order.findIndex((link) => link.href === path)
  return {
    path,
    section,
    group: section?.groups.find((group) => group.links.some((link) => link.href === path)),
    previous: index > 0 ? order[index - 1] : undefined,
    next: index >= 0 ? order[index + 1] : undefined,
  }
}
