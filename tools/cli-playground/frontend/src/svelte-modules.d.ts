// Svelte's checker removes this declaration from the installed `svelte` types,
// which the linter's own TypeScript program needs to resolve component imports.
declare module "*.svelte" {
  import type { Component } from "svelte";

  const component: Component;
  export default component;
}
