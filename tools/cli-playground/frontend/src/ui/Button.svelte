<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Variant = "default" | "outline" | "ghost";
  type Size = "default" | "sm";
  let {
    variant = "default", size = "default", children, class: className, ...attributes
  }: HTMLButtonAttributes & { variant?: Variant; size?: Size } = $props();
  const variants = {
    default: "border border-ink bg-ink text-panel enabled:hover:bg-white",
    outline: "border border-line bg-surface text-ink enabled:hover:border-muted enabled:hover:bg-neutral-800",
    ghost: "text-detail enabled:hover:bg-surface enabled:hover:text-white",
  } satisfies Record<Variant, string>;
  const sizes = {
    default: "px-3 py-2 text-xs",
    sm: "px-2 py-1.5 text-[11px]",
  } satisfies Record<Size, string>;
</script>

<button type="button" data-slot="button" data-variant={variant} data-size={size}
  class={["group/button inline-flex shrink-0 items-center justify-center rounded-md transition-colors select-none disabled:opacity-50", variants[variant], sizes[size], className]}
  {...attributes}>
  {@render children?.()}
</button>
