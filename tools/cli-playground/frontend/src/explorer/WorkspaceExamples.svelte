<script lang="ts">
  import Button from "../ui/Button.svelte";
  import { files, shellExamples } from "./examples";
  import { quoteToken } from "./shell";

  let { editable, replaceLine }: { editable: boolean; replaceLine: (value: string) => void } = $props();
  const summaryStyle = "list-none py-2.5 text-[11px] text-detail hover:text-white";
</script>

<div class="mt-5 border-t border-line pt-2 text-[10px]">
  <details>
    <summary class={summaryStyle}>Sample files</summary>
    <ul class="my-2 flex flex-wrap gap-1.5">
      {#each files as file (file)}
        <li><Button variant="outline" size="sm" class="font-mono"
          disabled={!editable} aria-label={`Insert command to read ${file}`}
          onclick={() => replaceLine(`cat ${quoteToken(file)}`)}>{file}</Button></li>
      {/each}
    </ul>
  </details>
  <details>
    <summary class={summaryStyle}>Shell essentials</summary>
    <div class="my-2 grid gap-2">
      {#each shellExamples as { label, command } (command)}
        <Button variant="outline" class="flex-col items-start gap-1 text-left" disabled={!editable}
          aria-label={`Insert ${command}: ${label}`} onclick={() => replaceLine(command)}>
          <span class="text-muted">{label}</span><code class="wrap-anywhere text-ink">{command}</code>
        </Button>
      {/each}
    </div>
  </details>
</div>
