<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import { followLink } from "../lib/router.svelte";

  // one row of a grouped list: [icon] label + one-line sub on the
  // left, a trailing value or control on the right. With `href` it is
  // a link, with `onclick` a button (both show the chevron), without
  // either a static row. The dividers belong to the Group.

  let {
    label,
    sub = "",
    icon,
    href,
    onclick,
    disabled = false,
    current = false,
    chevron = true,
    trailing,
  }: {
    label: string;
    sub?: string;
    icon?: IconName;
    href?: string;
    onclick?: () => void;
    disabled?: boolean;
    current?: boolean;
    // the trailing chevron of a link or button row
    chevron?: boolean;
    trailing?: Snippet;
  } = $props();
</script>

{#snippet inner()}
  {#if icon}
    <span class="ico"><Icon name={icon} size={22} /></span>
  {/if}
  <span class="txt">
    <span class="lbl">{label}</span>
    {#if sub}<span class="sub">{sub}</span>{/if}
  </span>
  {@render trailing?.()}
  {#if chevron && (href || onclick)}
    <span class="chev"><Icon name="chevronRight" size={16} /></span>
  {/if}
{/snippet}

{#if href}
  <a
    class="row nav"
    {href}
    aria-current={current ? "page" : undefined}
    onclick={(event) => followLink(event, href)}
  >
    {@render inner()}
  </a>
{:else if onclick}
  <button class="row nav" {disabled} {onclick}>{@render inner()}</button>
{:else}
  <div class="row">{@render inner()}</div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 56px;
    padding: 10px 14px;
    width: 100%;
    text-align: left;
    color: var(--text);
  }
  .nav:hover:not(:disabled) {
    background: var(--hover);
  }
  .ico {
    flex: none;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    color: var(--accent-live);
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .lbl {
    font: var(--t-body);
    font-weight: 500;
  }
  .sub {
    font: var(--t-small);
    color: var(--mute);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    flex: none;
    color: var(--mute);
    display: grid;
  }
  .row:disabled {
    opacity: 0.5;
  }
</style>
