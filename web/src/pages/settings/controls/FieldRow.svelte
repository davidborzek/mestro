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
  import { hasPreviews } from "../../../lib/settingsSchema";

  // one row of a grouped list: label (+ one-line help, + the per-key
  // reset) on the left, the control on the right. Lists and
  // thumbnail tiles are too wide for that and sit below the label.

  let { field, onopenskin }: { field: Field; onopenskin?: (skin: string) => void } = $props();

  const overridden = $derived(isOverridden(field.key));
  const help = $derived(fieldHelp(field));
  const stacked = $derived(
    field.kind.type === "ordered-subset" ||
      field.kind.type === "permutation" ||
      field.kind.type === "text" ||
      hasPreviews(field),
  );

  function reset() {
    // an inherit-bool flips to Inherit immediately, the other
    // kinds show their new (default) value when the reply lands
    void resetField(field.key, field.kind.type === "inherit-bool" ? null : undefined);
  }
</script>

<div class="field" class:stacked>
  <div class="texts">
    <span class="label">{fieldLabel(field)}</span>
    {#if help}<span class="help">{help}</span>{/if}
    {#if overridden}
      <button class="text reset" onclick={reset}>{t("settings.reset")}</button>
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
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
    min-height: 56px;
    padding: 10px 14px;
  }
  .texts {
    flex: 1 1 120px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
  }
  .label {
    font: var(--t-body);
    font-weight: 500;
    color: var(--text);
  }
  .help {
    font: var(--t-small);
    color: var(--mute);
  }
  .reset {
    min-height: 28px;
    padding: 0;
    font: var(--t-small);
    font-weight: 600;
    color: var(--accent-live);
  }
  .control {
    flex: 0 1 auto;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
  }
  /* lists, tiles and text inputs take the full row below the label */
  .stacked .control {
    flex: 1 1 100%;
    justify-content: flex-start;
  }
</style>
