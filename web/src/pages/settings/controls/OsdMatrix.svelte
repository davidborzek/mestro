<script lang="ts">
  import type { Field } from "../../../lib/protocol";
  import { fieldValue, isOverridden, resetField, setField } from "../../../lib/settings.svelte";
  import {
    cellView,
    nextCellWrite,
    OSD_CONTEXTS,
    osdMatrix,
    type CellView,
    type MatrixRow,
    type OsdContext,
  } from "../../../lib/osdMatrix";
  import { t } from "../../../lib/i18n.svelte";
  import Group from "../../../components/Group.svelte";
  import Icon from "../../../components/Icon.svelte";

  // which pop-ups show where: a row per kind, a column per place.
  // "Everywhere" is the base switch; the Now Playing and VU columns
  // are overrides that follow it until set (dashed). One tap on an
  // override cycles inherit → on → off → inherit (see osdMatrix.ts).

  let { fields, title }: { fields: Field[]; title: string } = $props();

  const rows = $derived(osdMatrix(fields) ?? []);
  const columnLabel = (context: OsdContext) =>
    context === "vu" ? t("osd.vu") : t("osd.nowPlaying");
  const rowLabel = (row: MatrixRow) => t(`osd.row.${row.row}`);

  const everywhereOn = (row: MatrixRow) => fieldValue(row.everywhere) === true;
  const view = (row: MatrixRow, context: OsdContext): CellView => {
    const key = row.contexts[context];
    return cellView(fieldValue(key), everywhereOn(row), isOverridden(key));
  };

  function stateText(cell: CellView): string {
    if (cell.state === "inherit") {
      return `${t("settings.inherit")} (${cell.shown ? t("settings.on") : t("settings.off")})`;
    }
    return cell.state === "on" ? t("settings.on") : t("settings.off");
  }

  function tapOverride(row: MatrixRow, context: OsdContext) {
    const key = row.contexts[context];
    const write = nextCellWrite(view(row, context));
    if (write.action === "set") void setField(key, write.value);
    else void resetField(key, null);
  }
</script>

<Group {title} help={t("osd.matrixHelp")}>
  <table>
    <thead>
      <tr>
        <th scope="col"><span class="sr-only">{t("osd.kind")}</span></th>
        <th scope="col">{t("osd.everywhere")}</th>
        {#each OSD_CONTEXTS as context (context)}
          <th scope="col">{columnLabel(context)}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as row (row.row)}
        <tr>
          <th scope="row">{rowLabel(row)}</th>
          <td>
            <button
              class="cell"
              role="checkbox"
              aria-checked={everywhereOn(row)}
              aria-label="{rowLabel(row)}, {t('osd.everywhere')}"
              onclick={() => void setField(row.everywhere, !everywhereOn(row))}
            >
              <span class="box" class:on={everywhereOn(row)}>
                {#if everywhereOn(row)}<Icon name="check" size={16} />{/if}
              </span>
            </button>
          </td>
          {#each OSD_CONTEXTS as context (context)}
            {@const cell = view(row, context)}
            <td>
              <button
                class="cell"
                aria-label="{rowLabel(row)}, {columnLabel(context)}: {stateText(cell)}"
                onclick={() => tapOverride(row, context)}
              >
                <span
                  class="box"
                  class:on={cell.state === "on"}
                  class:inherit={cell.state === "inherit"}
                >
                  {#if cell.shown}<Icon name="check" size={16} />{/if}
                </span>
              </button>
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</Group>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
  }
  thead th {
    font: var(--t-small);
    font-weight: 500;
    color: var(--mute);
    text-align: center;
    padding: var(--sp-3) 2px var(--sp-1);
  }
  thead th:first-child,
  tbody th {
    text-align: left;
    padding-left: var(--sp-3);
  }
  tbody th {
    font: var(--t-body);
    font-weight: 500;
    padding-right: var(--sp-2);
  }
  tbody tr {
    border-top: 1px solid var(--hairline);
  }
  tbody tr:first-child {
    border-top: 0;
  }
  td {
    text-align: center;
    padding: 0;
    width: 56px;
  }
  .cell {
    width: 100%;
    height: 48px;
    display: grid;
    place-items: center;
  }
  .box {
    width: 26px;
    height: 26px;
    border-radius: var(--r-8);
    display: grid;
    place-items: center;
    border: 1.5px solid var(--line-strong);
    color: var(--accent-ink);
  }
  .box.on {
    background: var(--accent-live);
    border-color: var(--accent-live);
  }
  /* an unset override: dashed, the follow-through tick in grey */
  .box.inherit {
    border-style: dashed;
    color: var(--mute);
  }
</style>
