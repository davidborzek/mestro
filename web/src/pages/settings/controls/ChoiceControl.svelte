<script lang="ts">
  import type { Field, Option } from "../../../lib/protocol";
  import {
    fieldLabel,
    fieldValue,
    optionHelp,
    setField,
    valueTexts,
  } from "../../../lib/settings.svelte";
  import { formatValue, hasPreviews, prefersDropdown } from "../../../lib/settingsSchema";
  import Segmented from "../../../components/Segmented.svelte";
  import Sheet from "../../../components/Sheet.svelte";
  import Icon from "../../../components/Icon.svelte";
  import LayoutSketch, {
    SKETCHES,
    type SketchLayout,
  } from "../../../components/LayoutSketch.svelte";

  // choice: up to three options fit the segmented control — except
  // language-like fields, which always open the dropdown because the
  // list grows — the rest open a bottom sheet with the option list.
  // Options with thumbnails (clock styles) render as image tiles instead.

  let {
    field,
    disabled = false,
  }: {
    field: Field;
    disabled?: boolean;
  } = $props();

  const kind = $derived(field.kind.type === "choice" ? field.kind : { options: [] });
  const options = $derived(kind.options);
  const current = $derived(fieldValue(field.key));
  const text = $derived(formatValue(field, current, valueTexts()));
  // the layout pickers have no server preview: a drawn sketch
  const sketches = $derived(SKETCHES[field.key] ?? []);
  const sketched = $derived(sketches.length > 0);
  const sketchOf = (value: string): SketchLayout | undefined =>
    sketches.find((layout) => layout === value);
  const tiles = $derived(sketched || hasPreviews(field));
  const segmented = $derived(!tiles && options.length <= 3 && !prefersDropdown(field.key));

  let open = $state(false);

  function pick(value: string) {
    open = false;
    void setField(field.key, value);
  }

  function label(option: Option): string {
    return valueTexts().optionLabel(option);
  }
</script>

{#if tiles}
  <div class="tiles" role="listbox" aria-label={fieldLabel(field)}>
    {#each options as option (option.value)}
      <button
        class="tile"
        class:active={option.value === current}
        {disabled}
        role="option"
        aria-selected={option.value === current}
        onclick={() => pick(option.value)}
      >
        <span class="thumb">
          {#if sketchOf(option.value)}
            <LayoutSketch layout={sketchOf(option.value)!} />
          {:else if option.preview}
            <img src={option.preview} alt={label(option)} loading="lazy" />
          {/if}
          {#if option.value === current && !sketched}
            <span class="check"><Icon name="check" size={16} /></span>
          {/if}
        </span>
        <!-- a sketch fills its tile: the check sits by the name -->
        <span class="name">
          {#if sketched && option.value === current}<Icon name="check" size={14} />{/if}
          {label(option)}
        </span>
      </button>
    {/each}
  </div>
{:else if segmented}
  <Segmented
    label={fieldLabel(field)}
    items={options.map((option) => ({
      value: option.value,
      label: valueTexts().optionLabel(option),
    }))}
    active={[String(current ?? "")]}
    {disabled}
    onselect={(value) => void setField(field.key, value)}
  />
{:else}
  <button class="select" {disabled} onclick={() => (open = true)}>
    <span class="value">{text}</span>
    <Icon name="chevronDown" size={18} />
  </button>
  <Sheet bind:open title={fieldLabel(field)}>
    <div class="options">
      {#each options as option (option.value)}
        <button
          class="option"
          class:active={option.value === current}
          onclick={() => pick(option.value)}
        >
          <span class="option-text">
            <span class="option-label">{valueTexts().optionLabel(option)}</span>
            {#if optionHelp(field, option)}
              <span class="option-help">{optionHelp(field, option)}</span>
            {/if}
          </span>
          {#if option.value === current}
            <Icon name="check" size={20} />
          {/if}
        </button>
      {/each}
    </div>
  </Sheet>
{/if}

<style>
  .select {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 36px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .select .value {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .select :global(svg) {
    color: var(--mute);
  }
  .options {
    display: flex;
    flex-direction: column;
  }
  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 48px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font-size: 15px;
    color: var(--text);
  }
  .option-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2) 0;
    text-align: left;
  }
  .option-help {
    font-size: 13px;
    line-height: 1.35;
    font-weight: 400;
    color: var(--mute);
  }
  .option.active {
    color: var(--accent-live);
    font-weight: 650;
  }
  .option:active {
    background: var(--pill);
  }

  /* ── thumbnail tiles (clock styles): 5:3 boxes, lazily filled ── */
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--sp-2);
    width: 100%;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: 0;
    background: none;
    text-align: center;
  }
  /* the fixed aspect box reserves the tile's space before the
     image arrives — no layout shift while the previews load */
  .thumb {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 5 / 3;
    border-radius: var(--r-8);
    border: 1px solid var(--hairline);
    background: var(--pill);
    overflow: hidden;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .tile.active .thumb {
    border-color: var(--accent-live);
    box-shadow: inset 0 0 0 1px var(--accent-live);
  }
  .check {
    position: absolute;
    right: 6px;
    bottom: 6px;
    width: 22px;
    height: 22px;
    border-radius: 11px;
    background: var(--accent-live);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--panel);
  }
  .name {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    font-size: 13px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile.active .name {
    color: var(--accent-live);
    font-weight: 650;
  }
  .tile:disabled {
    opacity: 0.4;
  }
</style>
