<script lang="ts">
  import type { Snippet } from "svelte";

  // one grouped list: a small heading, then ONE surface holding the
  // rows with dividers between them (no border per row, no card per
  // field). `inset` is where the dividers start — 14 px for plain
  // rows, past the icon (52 px) for navigation rows.

  let {
    title,
    action,
    help,
    inset = 14,
    tone = "default",
    children,
  }: {
    title?: string;
    // the danger zone's heading is red
    tone?: "default" | "danger";
    // a text button at the heading's right edge (the font table's reset)
    action?: Snippet;
    help?: string;
    inset?: number;
    children: Snippet;
  } = $props();
</script>

<section class="group">
  {#if title}
    <div class="head">
      <h2 class:danger={tone === "danger"}>{title}</h2>
      {@render action?.()}
    </div>
  {/if}
  <div class="list" style:--inset="{inset}px">
    {@render children()}
  </div>
  {#if help}<p class="help">{help}</p>{/if}
</section>

<style>
  .group {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 28px;
    padding: 0 var(--sp-1) var(--sp-2);
  }
  h2 {
    font: var(--t-head);
    color: var(--mute);
  }
  h2.danger {
    color: var(--danger);
  }
  .list {
    background: var(--surface);
    border-radius: var(--r-12);
    overflow: hidden;
  }
  .list > :global(*) {
    position: relative;
  }
  .list > :global(* + *)::before {
    content: "";
    position: absolute;
    top: 0;
    left: var(--inset);
    right: 0;
    border-top: 1px solid var(--hairline);
  }
  .help {
    font: var(--t-small);
    color: var(--mute);
    padding: var(--sp-2) var(--sp-1) 0;
  }
</style>
