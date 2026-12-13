<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAnchorAttributes } from "svelte/elements";
  import { followLink } from "../lib/router.svelte";

  // a real <a> so every browser affordance works (middle click,
  // modifiers, copy link); only plain left clicks are intercepted
  let {
    href,
    children,
    ...rest
  }: { href: string; children?: Snippet } & Omit<HTMLAnchorAttributes, "href" | "children"> =
    $props();

  const onclick = (event: MouseEvent) => followLink(event, href ?? "");
</script>

<a {href} {onclick} {...rest}>{@render children?.()}</a>
