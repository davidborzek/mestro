<script lang="ts">
  import type { Field } from "../../../lib/protocol";
  import { isOverridden, resetField, fieldValue, setField } from "../../../lib/settings.svelte";
  import {
    canStepFont,
    fontResetKeys,
    fontTable,
    stepFont,
    type FontCell,
    type FontRow,
  } from "../../../lib/fontTable";
  import { t } from "../../../lib/i18n.svelte";
  import Group from "../../../components/Group.svelte";
  import Stepper from "../../../components/Stepper.svelte";

  // the Now Playing font group as a table: a row per text line, a
  // stepper per size and weight, bounded by the schema's min/max/step.
  // The group's reset clears every font key the settings overlay set.

  let { fields, title }: { fields: Field[]; title: string } = $props();

  const rows = $derived(fontTable(fields) ?? []);
  const resetKeys = $derived(fontResetKeys(rows, isOverridden));
  const lineLabel = (row: FontRow) => t(`font.${row.line}`);

  const shown = (cell: FontCell) => {
    const value = fieldValue(cell.key);
    return typeof value === "number" ? `${value}${cell.unit ? ` ${cell.unit}` : ""}` : "—";
  };

  function step(cell: FontCell, direction: 1 | -1) {
    void setField(cell.key, stepFont(cell, fieldValue(cell.key), direction));
  }

  function resetAll() {
    for (const key of resetKeys) void resetField(key);
  }
</script>

<Group {title}>
  {#snippet action()}
    <button class="text reset" disabled={resetKeys.length === 0} onclick={resetAll}>
      {t("settings.reset")}
    </button>
  {/snippet}
  <table>
    <thead>
      <tr>
        <th scope="col"><span class="sr-only">{t("font.line")}</span></th>
        <th scope="col">{t("font.size")}</th>
        <th scope="col">{t("font.weight")}</th>
      </tr>
    </thead>
    <tbody>
      {#each rows as row (row.line)}
        <tr>
          <th scope="row">{lineLabel(row)}</th>
          {#each [row.size, row.weight] as cell, column (cell.key)}
            {@const current = fieldValue(cell.key)}
            <td>
              <Stepper
                label="{lineLabel(row)} {column === 0 ? t('font.size') : t('font.weight')}"
                text={shown(cell)}
                canDecrease={canStepFont(cell, current, -1)}
                canIncrease={canStepFont(cell, current, 1)}
                ondecrease={() => step(cell, -1)}
                onincrease={() => step(cell, 1)}
              />
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</Group>

<style>
  .reset {
    min-height: 28px;
    font: var(--t-small);
    font-weight: 600;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  thead th {
    font: var(--t-small);
    font-weight: 500;
    color: var(--mute);
    text-align: left;
    padding: var(--sp-3) var(--sp-3) var(--sp-1);
  }
  tbody th {
    font: var(--t-body);
    font-weight: 500;
    text-align: left;
    width: 30%;
    padding: var(--sp-2) var(--sp-3);
  }
  td {
    padding: var(--sp-2) var(--sp-2);
  }
  tbody tr {
    border-top: 1px solid var(--hairline);
  }
  tbody tr:first-child {
    border-top: 0;
  }
</style>
