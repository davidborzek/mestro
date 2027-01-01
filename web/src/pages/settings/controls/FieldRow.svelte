<script lang="ts">
  import type { Field } from "../../../lib/protocol";
  import {
    fieldHelp,
    fieldLabel,
    fieldValue,
    isOverridden,
    resetField,
    setField,
  } from "../../../lib/settings.svelte";
  import { t } from "../../../lib/i18n.svelte";
  import SwitchControl from "./SwitchControl.svelte";
  import ChoiceControl from "./ChoiceControl.svelte";
  import SliderControl from "./SliderControl.svelte";
  import ChipListControl from "./ChipListControl.svelte";
  import TriStateControl from "./TriStateControl.svelte";
  import TextControl from "./TextControl.svelte";
  import WeightControl, { isWeightField } from "./WeightControl.svelte";
  import { hasPreviews, prefersDropdown } from "../../../lib/settingsSchema";

  // one settings entry: label + help on the left, the control on
  // the right; wide controls (sliders, chip lists) move below the
  // label. Overridden fields offer the per-key reset.

  let { field, onopenskin }: { field: Field; onopenskin?: (skin: string) => void } = $props();

  const overridden = $derived(isOverridden(field.key));
  const help = $derived(fieldHelp(field));
  // wide controls (sliders, chip lists, segmented) wrap below the
  // label — a segmented row never squeezes the label on a phone;
  // thumbnail choices wrap too (they render as image tiles)
  const wide = $derived(
    field.kind.type === "number" ||
      field.kind.type === "percent" ||
      field.kind.type === "ordered-subset" ||
      field.kind.type === "permutation" ||
      field.kind.type === "inherit-bool" ||
      field.kind.type === "text" ||
      hasPreviews(field) ||
      // a segmented control wraps; a dropdown (language-like keys)
      // stays beside its label like every other select
      (field.kind.type === "choice" &&
        field.kind.options.length <= 3 &&
        !prefersDropdown(field.key)),
  );

  function reset() {
    // an inherit-bool flips to Inherit immediately, the other
    // kinds show their new (default) value when the reply lands
    void resetField(field.key, field.kind.type === "inherit-bool" ? null : undefined);
  }
</script>

<div class="field" class:wide>
  <!-- the label (with its help) and a small reset link under it;
       a wide control goes below, an inline one sits to the right -->
  <div class="texts">
    <div class="head">
      <span class="label">{fieldLabel(field)}</span>
      {#if overridden && wide}
        <button class="reset" onclick={reset}>{t("settings.reset")}</button>
      {/if}
    </div>
    {#if help}<span class="help">{help}</span>{/if}
    {#if overridden && !wide}
      <button class="reset" onclick={reset}>{t("settings.reset")}</button>
    {/if}
  </div>
  <div class="control">
    {#if field.kind.type === "bool"}
      <SwitchControl
        label={fieldLabel(field)}
        value={fieldValue(field.key) === true}
        onchange={(next) => void setField(field.key, next)}
      />
    {:else if field.kind.type === "choice"}
      <ChoiceControl {field} />
    {:else if field.kind.type === "number" && isWeightField(field.key)}
      <WeightControl {field} />
    {:else if field.kind.type === "number" || field.kind.type === "percent"}
      <SliderControl {field} />
    {:else if field.kind.type === "ordered-subset" || field.kind.type === "permutation"}
      <ChipListControl {field} onopen={onopenskin} />
    {:else if field.kind.type === "inherit-bool"}
      <TriStateControl {field} />
    {:else if field.kind.type === "text"}
      <TextControl {field} />
    {/if}
  </div>
</div>

<style>
  .field {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
  }
  .texts {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* a wide row keeps its reset on the label's line, so the label
     sits right over its control */
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .field.wide .reset {
    margin: -6px -6px -6px 0;
  }
  .label {
    font-size: 15px;
    color: var(--text);
  }
  /* inline rows: a long label wraps beside the control instead of
     being cut off */
  .field:not(.wide) .label {
    overflow-wrap: anywhere;
  }
  .help {
    font-size: 12px;
    color: var(--mute);
  }
  /* a quiet text link under the label: it never takes width from
     the label or the control, so every row lines up the same */
  .reset {
    align-self: flex-start;
    min-height: 28px;
    margin-left: -6px;
    padding: 0 6px;
    border-radius: var(--r-8);
    font-size: 13px;
    font-weight: 600;
    color: var(--accent-live);
  }
  .control {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    text-align: right;
  }
  /* wide controls wrap below the label */
  .field.wide {
    flex-wrap: wrap;
  }
  .field.wide .texts {
    flex-basis: 100%;
  }
  .field.wide .control {
    flex: 1 1 100%;
    /* a flex item's min-width is its content: without this a wide
       control (the VU rows) pushes past the screen edge */
    min-width: 0;
    justify-content: flex-start;
  }
</style>
