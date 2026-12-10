import { useEffect, useState } from "react"
import { CodeBlock, CodeBlockHeader, CodeBlockTitle, CodeBlockContent } from "./ui/code-block"

export default function CommandExample({ title, value }: { title: string; value: string }) {
  const [status, setStatus] = useState("")

  useEffect(() => {
    if (!status) return
    const timeout = setTimeout(() => setStatus(""), 2400)
    return () => clearTimeout(timeout)
  }, [status])

  async function copy() {
    try {
      await navigator.clipboard.writeText(value)
      setStatus("Copied")
    } catch {
      setStatus("Select the text to copy")
    }
  }

  return (
    <CodeBlock>
      <CodeBlockHeader>
        <CodeBlockTitle>{title}</CodeBlockTitle>
        <button type="button" onClick={copy} data-slot="code-block-copy-button" aria-label="Copy command">
          Copy
        </button>
      </CodeBlockHeader>
      <CodeBlockContent>{value}</CodeBlockContent>
      <output className="sr-only">{status}</output>
    </CodeBlock>
  )
}
