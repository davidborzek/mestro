<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { t } from "../../lib/i18n.svelte";

  // the About page: the player's version and name. Updates live on
  // their own page, diagnostics on the Advanced one, the app's
  // language in the settings list itself.

  const playerName = $derived(remoteState.player.name || device.configPlayer);
</script>

<section class="card">
  <h2>{t("info.section")}</h2>
  <dl>
    <div class="line">
      <dt>{t("info.version")}</dt>
      <dd>{device.version}</dd>
    </div>
    {#if playerName}
      <div class="line">
        <dt>{t("info.player")}</dt>
        <dd>{playerName}</dd>
      </div>
    {/if}
  </dl>
</section>

<style>
  dl {
    display: flex;
    flex-direction: column;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 44px;
  }
  dt {
    font-size: 15px;
    color: var(--dim);
  }
  dd {
    font-size: 15px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow-wrap: anywhere;
  }
</style>
