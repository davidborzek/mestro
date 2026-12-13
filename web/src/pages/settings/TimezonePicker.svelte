<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { filterZones, zoneLabel } from "../../lib/timezone";
  import {
    timezoneActions as actions,
    timezonePicker as picker,
  } from "../../lib/systemFacts.svelte";
  import Icon from "../../components/Icon.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import Sheet from "../../components/Sheet.svelte";

  // the timezone row of the Network & time section: the zone the player runs
  // in, a searchable list of the device's zoneinfo. Choosing one
  // writes it on the device, which restarts the player to apply it
  // (no unsafe tzset) — the reconnect banner covers the gap. The
  // picker state is shared (lib/systemFacts) with the list summary.

  let open = $state(false);
  let query = $state("");

  const shown = $derived(filterZones(picker.zones, query));
  // the explicit choice, else the zone the player runs in (automatic)
  const label = $derived(
    picker.chosen
      ? zoneLabel(picker.chosen)
      : picker.current
        ? zoneLabel(picker.current)
        : t("timezone.unknown"),
  );

  function pick(zone: string) {
    open = false;
    void actions.pick(zone);
  }
</script>

{#if picker.loaded && picker.zones.length > 0}
  <ListRow
    label={t("timezone.row")}
    disabled={picker.applying}
    onclick={() => ((query = ""), (open = true))}
  >
    {#snippet trailing()}
      <span class="value">
        {#if picker.applying}
          <span class="dot pulse"></span> {t("timezone.applying")}
        {:else}
          <span class="zone">{label}</span>
          {#if !picker.chosen}<span class="auto">{t("timezone.auto")}</span>{/if}
        {/if}
      </span>
    {/snippet}
  </ListRow>
{/if}
{#if picker.error}
  <div class="err" role="alert"><Icon name="alert" size={16} /> {picker.error}</div>
{/if}

<Sheet bind:open title={t("timezone.title")}>
  <input
    class="search"
    type="search"
    placeholder={t("timezone.search")}
    aria-label={t("timezone.search")}
    bind:value={query}
  />
  <div class="options">
    {#each shown as zone (zone)}
      <button
        class="option"
        class:active={zone === (picker.chosen || picker.current)}
        onclick={() => pick(zone)}
      >
        <span class="option-label">{zoneLabel(zone)}</span>
        {#if zone === (picker.chosen || picker.current)}
          <Icon name="check" size={20} />
        {/if}
      </button>
    {:else}
      <p class="hint">{t("timezone.none")}</p>
    {/each}
  </div>
  <p class="hint">{t("timezone.hint")}</p>
</Sheet>

<style>
  .value {
    min-width: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    column-gap: var(--sp-2);
    font: var(--t-body);
    color: var(--dim);
    text-align: right;
  }
  /* a long zone wraps inside the row instead of pushing the
     chevron out of the card */
  .zone {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .auto {
    font: var(--t-small);
    color: var(--mute);
  }
  .err {
    padding: var(--sp-3) 14px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--accent-live);
  }
  .dot.pulse {
    animation: tz-pulse 1.2s ease-in-out infinite;
  }
  @keyframes tz-pulse {
    50% {
      opacity: 0.3;
    }
  }
  .search {
    width: 100%;
    min-height: 44px;
    margin-bottom: var(--sp-2);
    padding: 0 var(--sp-3);
    border: 1px solid var(--hairline);
    border-radius: var(--r-10);
    background: var(--surface-2);
    font: var(--t-body);
    color: var(--text);
  }
  .options {
    display: flex;
    flex-direction: column;
    max-height: 50vh;
    overflow-y: auto;
  }
  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 44px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font: var(--t-body);
    color: var(--text);
    text-align: left;
  }
  .option.active {
    color: var(--accent-live);
    font-weight: 650;
  }
  .option:active {
    background: var(--pill);
  }
  .hint {
    margin-top: var(--sp-3);
    font: var(--t-small);
    color: var(--dim);
  }
</style>
