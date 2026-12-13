<script lang="ts">
  import type { OverviewGroup } from "../../lib/settingsOverview";
  import { overviewGroupTitle, sectionStatus, sectionTitleOf } from "../../lib/settings.svelte";
  import { sectionIcon } from "../../lib/settingsIcons";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";

  // the phone's settings overview: one grouped list per overview
  // group, a row per section with its icon, name and status line

  let { groups }: { groups: OverviewGroup[] } = $props();
</script>

{#each groups as group (group.id)}
  <Group title={overviewGroupTitle(group.id)} inset={52}>
    {#each group.sectionIds as id (id)}
      <ListRow
        icon={sectionIcon(id)}
        label={sectionTitleOf(id)}
        sub={sectionStatus(id)}
        href={`/settings/${id}`}
      />
    {/each}
  </Group>
{/each}
