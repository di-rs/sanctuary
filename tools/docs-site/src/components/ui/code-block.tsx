import type { ComponentProps } from "react"

export function CodeBlock(props: ComponentProps<"div">) {
  return <div data-slot="code-block" data-variant="default" data-size="default" className="code-block flex min-w-0 flex-col overflow-hidden" {...props} />
}

export function CodeBlockHeader(props: ComponentProps<"div">) {
  return <div data-slot="code-block-header" className="flex min-w-0 shrink-0 items-center justify-between gap-4" {...props} />
}

export function CodeBlockTitle(props: ComponentProps<"div">) {
  return <div data-slot="code-block-title" className="min-w-0 truncate" {...props} />
}

export function CodeBlockContent({ children, ...props }: ComponentProps<"pre">) {
  return (
    <pre data-slot="code-block-content" dir="ltr" className="min-h-0 min-w-0 overflow-auto text-start font-mono" {...props}>
      <code data-slot="code-block-code" className="grid min-w-max content-start">{children}</code>
    </pre>
  )
}
