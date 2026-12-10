<script lang="ts">
  let { code }: { code: string } = $props();
</script>

<div data-slot="code-block" class="relative flex w-full min-w-0 flex-col overflow-hidden rounded-md border border-line bg-surface">
  <pre data-slot="code-block-content" dir="ltr" class="min-w-0 px-3 py-2.5 text-start font-mono text-sm leading-relaxed wrap-anywhere whitespace-pre-wrap text-ink"><code data-slot="code-block-code">{code}</code></pre>
</div>
