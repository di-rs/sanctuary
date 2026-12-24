export interface Document {
  file: string
  route: string
  label: string
}

const boxie = (name: string, slug: string, label: string): Document => ({ file: `packages/boxie/docs/${name}.md`, route: `/boxie/${slug}/`, label })
const shish = (name: string, slug: string, label: string): Document => ({ file: `packages/shish/docs/${name}.md`, route: `/shish/${slug}/`, label })
const project = (name: string, slug: string, label: string): Document => ({ file: `docs/${name}.md`, route: `/project/${slug}/`, label })

/** Markdown kept beside the code and published as a reference page. */
export const documents: Document[] = [
  boxie("run-a-script", "run-a-script", "Run a script"),
  boxie("consumer-api", "api", "Consumer API"),
  boxie("architecture", "architecture", "Architecture"),
  boxie("execution", "execution", "Execution and recovery"),
  boxie("admission", "admission", "Admission"),
  boxie("dispatch-decision", "dispatch", "Dispatch"),
  boxie("temporal", "temporal", "Temporal"),
  boxie("deployment", "deployment", "Deploy"),
  boxie("configuration", "configuration", "Configure"),
  boxie("database", "database", "Database"),
  boxie("observability", "observability", "Observe"),
  shish("compatibility", "compatibility", "Compatibility"),
  shish("compatibility-gaps", "gaps", "Known gaps"),
  shish("durability", "durability", "Durability"),
  shish("architecture", "architecture", "Architecture"),
  shish("testing", "testing", "Testing"),
  project("platform-direction", "direction", "Direction"),
  project("thread-model", "threat-model", "Threat model"),
  project("local-development", "local-development", "Local development"),
  project("cli-development", "cli-development", "Developing a command"),
  project("cli-release-builds", "release-builds", "Release builds"),
  project("merge-policy", "merge-policy", "Merge policy"),
  project("dependency-updates", "dependency-updates", "Dependency updates"),
]
