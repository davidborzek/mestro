<script lang="ts" module>
  // the named font-weight steps; the stored value stays the number
  export const WEIGHT_STEPS = [300, 400, 500, 600, 700] as const;
  export const isWeightField = (key: string): boolean => /\.font\.[a-z]+-weight$/.test(key);
</script>

<script lang="ts">
  import type { Field } from "../../../lib/protocol";
  import { fieldLabel, fieldValue, setField } from "../../../lib/settings.svelte";
  import { t, type Key } from "../../../lib/i18n.svelte";

  // a font weight as five steps, each an "Aa" drawn in its weight;
  // a config value between the steps (100, 800) highlights none
  let { field, disabled = false }: { field: Field; disabled?: boolean } = $props();

  const current = $derived(Number(fieldValue(field.key)));
  const name = (weight: number): string => t(`settings.weight.${weight}` as Key);
</script>

<div class="row">
  <div class="steps" role="radiogroup" aria-label={fieldLabel(field)}>
    {#each WEIGHT_STEPS as weight (weight)}
      <button
        class={["step", { on: current === weight }]}
        role="radio"
        aria-checked={current === weight}
        aria-label={name(weight)}
        title={name(weight)}
        {disabled}
        onclick={() => void setField(field.key, weight)}
      >
        <span class="glyph" style:font-weight={weight}>Aa</span>
      </button>
    {/each}
  </div>
  <!-- the step's name where the slider shows its value -->
  <span class="name">
    {WEIGHT_STEPS.includes(current as (typeof WEIGHT_STEPS)[number]) ? name(current) : current}
  </span>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
  }
  .steps {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    height: 40px;
    padding: 2px;
    gap: 2px;
    border-radius: 20px;
    background: var(--pill);
  }
  .step {
    flex: 1 1 0;
    min-width: 36px;
    border-radius: 18px;
    color: var(--dim);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .glyph {
    font-size: 17px;
  }
  .step.on {
    background: var(--pill-active);
    color: var(--text);
  }
  .step:disabled {
    opacity: 0.4;
  }
  .name {
    flex: 0 0 auto;
    min-width: 5ch;
    text-align: right;
    font-size: 13px;
    color: var(--dim);
  }
</style>
