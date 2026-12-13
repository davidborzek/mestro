<script lang="ts">
  import type { OverviewGroup } from "../../lib/settingsOverview";
  import { overviewGroupTitle, sectionTitleOf } from "../../lib/settings.svelte";
  import { sectionIcon } from "../../lib/settingsIcons";
  import { t } from "../../lib/i18n.svelte";
  import { followLink, scrollable } from "../../lib/router.svelte";
  import Icon from "../../components/Icon.svelte";
  import markUrl from "../../assets/mark.svg";
  import SettingsFooter from "./SettingsFooter.svelte";

  // the wide layout's sidebar: the overview's groups, brand mark on
  // top. Exactly one item is current (activeId decides, see
  // settingsOverview.ts); the current one carries aria-current.

  let { groups, activeId }: { groups: OverviewGroup[]; activeId: string | null } = $props();
</script>

<nav class="side" aria-label={t("settings.title")} use:scrollable={"settings-list"}>
  <div class="brand"><img src={markUrl} width="26" height="26" alt="" />mestro</div>
  {#each groups as group (group.id)}
    <div class="group">
      <h2>{overviewGroupTitle(group.id)}</h2>
      {#each group.sectionIds as id (id)}
        <a
          class="item"
          class:on={id === activeId}
          href={`/settings/${id}`}
          aria-current={id === activeId ? "page" : undefined}
          onclick={(event) => followLink(event, `/settings/${id}`)}
        >
          <span class="ico"><Icon name={sectionIcon(id)} size={18} /></span>
          {sectionTitleOf(id)}
        </a>
      {/each}
    </div>
  {/each}
  <SettingsFooter />
</nav>

<style>
  .side {
    position: sticky;
    top: var(--bar-total);
    max-height: calc(100dvh - var(--bar-total));
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 0 var(--sp-2) var(--sp-6);
    border-right: 1px solid var(--hairline);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px 2px;
    font: var(--t-body);
    font-size: 17px;
    font-weight: 650;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  h2 {
    font: var(--t-head);
    color: var(--mute);
    padding: 4px 10px 6px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 38px;
    padding: 0 10px;
    border-radius: var(--r-8);
    color: var(--dim);
    font: var(--t-body);
    font-weight: 500;
  }
  .item:hover {
    background: var(--hover);
  }
  .ico {
    flex: none;
    width: 20px;
    display: grid;
    place-items: center;
    color: var(--mute);
  }
  .item.on {
    background: var(--accent-soft);
    color: var(--text);
  }
  .item.on .ico {
    color: var(--accent-live);
  }
</style>
