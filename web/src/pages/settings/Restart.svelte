<script lang="ts">
  import { device, socket } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import ConfirmSheet from "../../components/ConfirmSheet.svelte";
  import ResetSheet from "../../components/ResetSheet.svelte";

  // the Restart & reset page: a quick restart, and on a build
  // with the capability the factory reset's danger zone.

  let confirming = $state(false);
  let restarting = $state(false);
  let resetSheet = $state(false);
  let resetting = $state(false);

  async function restart() {
    restarting = true;
    try {
      await socket.send({ op: "settings", action: "restart" });
    } catch {
      // the socket drops while the player reboots — the banner
      // covers the gap and the socket reconnects on its own
    }
  }

  async function factoryReset(wifiToo: boolean) {
    resetting = true;
    try {
      await socket.send({ op: "settings", action: "factory-reset", wifi: wifiToo });
    } catch {
      // the socket drops while the player restarts; the reconnect's
      // handshake sees the cookie gone and lands on the pair screen
    }
  }
</script>

<section class="card">
  <h2 class="titled"><Icon name="restart" size={18} /> {t("system.restartTitle")}</h2>
  <p class="zone-hint">{t("system.restartHint")}</p>
  {#if restarting}
    <span class="pill"><span class="dot pulse"></span> {t("system.restarting")}</span>
  {:else}
    <button class="restart" onclick={() => (confirming = true)}>
      <Icon name="restart" size={20} />
      {t("system.restart")}
    </button>
  {/if}
</section>

{#if device.factoryReset}
  <section class="card dangerzone">
    <h2 class="zone titled"><Icon name="alert" size={18} /> {t("reset.zone")}</h2>
    <p class="zone-hint">{t("reset.zoneHint")}</p>
    {#if resetting}
      <span class="pill"><span class="dot pulse"></span> {t("reset.running")}</span>
    {:else}
      <button class="reset" onclick={() => (resetSheet = true)}>
        <Icon name="restart" size={20} />
        {t("reset.button")}
      </button>
    {/if}
  </section>
{/if}

<ConfirmSheet
  bind:open={confirming}
  title={t("system.restart")}
  message={t("system.restartConfirm")}
  confirmLabel={t("system.restart")}
  danger
  onconfirm={restart}
/>

<ResetSheet bind:open={resetSheet} onconfirm={factoryReset} />

<style>
  /* the actions: a pill, the same shape as everywhere; only the
     reset is red, a restart keeps every setting */
  .restart,
  .reset {
    align-self: flex-start;
    text-align: left;
    min-height: 40px;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-4);
    border: 1px solid color-mix(in srgb, var(--danger) 45%, transparent);
    border-radius: 20px;
    font-size: 15px;
    font-weight: 600;
    color: var(--danger);
  }
  .restart {
    border-color: var(--hairline);
    color: var(--text);
  }
  .zone {
    color: var(--danger);
  }
  .zone-hint {
    font-size: 13px;
    line-height: 1.45;
    color: var(--dim);
  }
  .dangerzone {
    border-color: color-mix(in srgb, var(--danger) 40%, transparent);
  }
</style>
