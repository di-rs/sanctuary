import { readdirSync, readFileSync } from "node:fs"
import { resolve } from "node:path"
import GithubSlugger from "github-slugger"
import MarkdownIt from "markdown-it"
import { createHighlighter } from "shiki"
import { parse } from "smol-toml"
import { documents } from "./documents.ts"

const root = resolve(process.cwd(), "../..")
const languages = ["sh", "json", "toml", "rust", "python", "yaml", "sql", "markdown", "diff"]
const highlighter = await createHighlighter({ themes: ["github-light", "github-dark-dimmed"], langs: languages })
const escapeHtml = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")
const markdown = new MarkdownIt({
  highlight(code, language) {
    if (language === "mermaid") return `<pre class="mermaid">${escapeHtml(code)}</pre>`
    if (!languages.includes(language)) return ""
    return highlighter.codeToHtml(code.replace(/\n$/u, ""), {
      lang: language,
      themes: { light: "github-light", dark: "github-dark-dimmed" },
      defaultColor: false,
    })
  },
})
markdown.renderer.rules["table_open"] = () => '<div class="table-wrap"><table>'
markdown.renderer.rules["table_close"] = () => "</table></div>"
const revision = process.env["VERCEL_GIT_COMMIT_SHA"] || process.env["GITHUB_SHA"] || "master"
const ref = encodeURIComponent(revision)
const source = new URL(`https://github.com/di-rs/sanctuary/blob/${ref}/`)
const rawSource = new URL(`https://raw.githubusercontent.com/di-rs/sanctuary/${ref}/`)

export const repositoryFile = (file: string) => new URL(file, source).href
export const read = (file: string) => readFileSync(resolve(root, file), "utf8")

export function cutExample() {
  const directory = "buildins/cut/tests"
  const title = read(`${directory}/inputs/movies1.tsv`).split("\n")[2]?.split("\t")[0]
  if (title !== "Les Misérables") throw new Error("Missing cut example title")
  const bytes = (data: Buffer) => Array.from(data, byte => byte.toString(16).padStart(2, "0"))
  const cells = bytes(Buffer.from(title))
  function selection(name: "byte" | "character", flag: "-b" | "-c") {
    const file = `${directory}/expected/tsv_${flag.slice(1)}8.out`
    const line = readFileSync(resolve(root, file), "latin1").split("\n")[2]
    if (!line) throw new Error(`Missing third output line in ${file}`)
    const raw = Buffer.from(line, "latin1")
    const output = raw.toString("utf8")
    const hex = bytes(raw).join(" ")
    const expected = bytes(Buffer.from(output)).join(" ")
    return { name, flag, hex, output, expected }
  }
  return { title, cells, byte: selection("byte", "-b"), character: selection("character", "-c") }
}

export function homeExample() {
  const file = "buildins/echo/tests/cases.toml"
  const suite = parse(read(file))
  const cases = suite["cases"]
  const row = Array.isArray(cases) && cases.find((entry) => typeof entry === "object" && entry !== null && "name" in entry && entry["name"] === "hello1")
  if (!row || typeof row !== "object" || !("args" in row)) throw new Error(`Missing hello1 in ${file}`)
  const args = row["args"]
  if (!Array.isArray(args) || !args.every((value) => typeof value === "string")) throw new Error(`Expected literal arguments for hello1 in ${file}`)
  const expected = "expect" in row ? row["expect"] : undefined
  const exact = expected && typeof expected === "object" && "stdout" in expected ? expected.stdout : undefined
  const filename = expected && typeof expected === "object" && "stdout_file" in expected ? expected.stdout_file : "hello1.out"
  if (typeof filename !== "string" || (exact !== undefined && typeof exact !== "string")) {
    throw new Error(`Invalid stdout expectation for hello1 in ${file}`)
  }
  const binary = suite["binary"]
  if (typeof binary !== "string") throw new Error(`Missing binary in ${file}`)
  const quote = (arg: string) => `'${arg.replaceAll("'", "'\"'\"'")}'`
  return {
    command: ["cargo run -q --locked -p", quote(binary), "--", ...args.map(quote)].join(" "),
    stdout: exact ?? read(`buildins/echo/tests/expected/${filename}`),
    file,
  }
}

export interface Command {
  name: string
  file: string
  purpose: string
}

function commandIndex(): Command[] {
  const section = read("README.md").match(/<!-- BEGIN generated CLI index -->([\s\S]+?)<!-- END generated CLI index -->/u)?.[1]
  if (!section) throw new Error("Missing generated command index in README.md")

  const cells = markdown.parse(section, {}).filter((token) => token.type === "inline").slice(2)
  const commands: Command[] = []
  for (let i = 0; i < cells.length; i += 2) {
    const link = cells[i]?.children
    const file = link?.at(0)?.attrGet("href")
    const name = link?.at(1)?.content
    const purpose = cells[i + 1]?.children?.map((token) => token.content).join("")
    if (typeof file !== "string" || !file || !name || !purpose) throw new Error("Invalid command in generated index")
    commands.push({ name, file, purpose })
  }
  if (!commands.length) throw new Error("The generated command index is empty")
  return commands
}

export const commands = commandIndex()
const routes = new Map(commands.map(({ file, name }) => [file, `/commands/${name}/`]))
for (const { file, route } of documents) routes.set(file, route)
routes.set("docs/architecture.md", "/architecture/")
routes.set("packages/boxie/README.md", "/boxie/")
routes.set("docs/cli-roadmap.md", "/roadmap/")
routes.set("docs/cli-measurements.md", "/measurements/")
routes.set("docs/linux-tail-method.md", "/measurements/linux-tail/")
export const measurementFiles = readdirSync(resolve(root, "docs/measurements")).filter((name) => name.endsWith(".csv")).sort()
for (const name of measurementFiles) routes.set(`docs/measurements/${name}`, `/measurements/${name}`)

function destination(href: string, file: string): string {
  if (href.startsWith("#")) return href
  const url = new URL(href, repositoryFile(file))
  if (url.origin !== source.origin || !url.pathname.startsWith(source.pathname)) return url.href
  const path = url.pathname.slice(source.pathname.length)
  if (path === "README.md" && (!url.hash || url.hash === "#commands")) return "/commands/"
  return (routes.get(path) || repositoryFile(path)) + url.search + url.hash
}

export interface Heading {
  id: string
  text: string
}

export interface Rendered {
  html: string
  title: string
  summary: string
  headings: Heading[]
  diagrams: boolean
}

export function renderDocument(file: string): Rendered {
  const body = read(file).replace(/^<!-- cli-example -->$/gmu, "")
  const tokens = markdown.parse(body, {})
  const slugger = new GithubSlugger()
  const headings: Heading[] = []
  let title = ""
  let summary = ""
  for (const [index, token] of tokens.entries()) {
    const text = () => tokens[index + 1]?.children?.filter((child) => child.type === "text" || child.type === "code_inline").map((child) => child.content).join("") || ""
    if (token.type === "heading_open") {
      const id = slugger.slug(tokens[index + 1]?.children?.map((child) => child.content).join("") || "")
      token.attrSet("id", id)
      if (token.tag === "h1" && !title) title = text()
      if (token.tag === "h2") headings.push({ id, text: text() })
    }
    if (token.type === "paragraph_open" && token.level === 0 && title && !summary) summary = text().replace(/\s+/gu, " ")
    for (const child of token.children || []) {
      if (child.type === "link_open") {
        const href = destination(String(child.attrGet("href") ?? ""), file)
        child.attrSet("href", href)
        if (href.startsWith("/measurements/") && href.endsWith(".csv")) child.attrSet("download", "")
      }
      if (child.type === "image") {
        const image = child.attrGet("src")
        if (typeof image === "string" && image) child.attrSet("src", new URL(image, new URL(file, rawSource)).href)
      }
    }
  }
  const html = markdown.renderer.render(tokens, markdown.options, {})
  return { html, title, summary, headings, diagrams: html.includes('<pre class="mermaid">') }
}

export const renderPage = (file: string) => renderDocument(file).html

/** Rows of the first table under a heading, so designed pages quote limits from their source. */
export function tableUnder(file: string, heading: string): string[][] {
  const lines = read(file).split("\n")
  const start = lines.findIndex((line) => /^#{2,4} /u.test(line) && line.replace(/^#+ /u, "") === heading)
  if (start < 0) throw new Error(`Missing heading "${heading}" in ${file}`)
  const first = lines.findIndex((line, index) => index > start && line.startsWith("|"))
  const rows: string[][] = []
  for (let index = first + 2; first > 0 && lines[index]?.startsWith("|"); index++) {
    rows.push((lines[index] ?? "").split("|").slice(1, -1).map((cell) => cell.trim().replaceAll("`", "")))
  }
  if (!rows.length) throw new Error(`No table under "${heading}" in ${file}`)
  return rows
}
