<script lang="ts">
  import type { Section } from "../../lib/protocol";
  import { fieldRuns } from "../../lib/settingsSchema";
  import { fontTable } from "../../lib/fontTable";
  import { osdMatrix } from "../../lib/osdMatrix";
  import { groupTitle, skinOf, visibleField } from "../../lib/settings.svelte";
  import Group from "../../components/Group.svelte";
  import FieldRow from "./controls/FieldRow.svelte";
  import FontTable from "./controls/FontTable.svelte";
  import OsdMatrix from "./controls/OsdMatrix.svelte";

  // one schema section: a grouped list per sub-group. The per-skin
  // VU options live one level deeper (`skin`), the section shows the
  // rest. The font and matrix groups get their tables; a schema that
  // lacks a table's keys falls back to plain rows.

  let {
    section,
    skin,
    onopenskin,
  }: { section: Section; skin: string | null; onopenskin: (skin: string) => void } = $props();

  const runs = $derived(
    fieldRuns(
      section.fields.filter((field) => {
        if (!visibleField(field)) return false;
        return skin ? skinOf(field.key) === skin : skinOf(field.key) === null;
      }),
    ),
  );
</script>

{#each runs as run (run.group ?? run.fields[0].key)}
  {#if run.group === "font" && fontTable(run.fields)}
    <FontTable fields={run.fields} title={groupTitle(run.group)} />
  {:else if run.group === "matrix" && osdMatrix(run.fields)}
    <OsdMatrix fields={run.fields} title={groupTitle(run.group)} />
  {:else}
    <Group title={run.group ? groupTitle(run.group) : undefined}>
      {#each run.fields as field (field.key)}
        <FieldRow {field} {onopenskin} />
      {/each}
    </Group>
  {/if}
{/each}
