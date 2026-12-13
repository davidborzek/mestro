<script lang="ts">
  import { device, socket } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import ConfirmSheet from "../../components/ConfirmSheet.svelte";
  import ResetSheet from "../../components/ResetSheet.svelte";

  // Restart & reset: the restart, and the factory reset in a red
  // danger zone at the end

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

<Group>
  <ListRow label={t("system.restart")}>
    {#snippet trailing()}
      {#if restarting}
        <span class="pill"><span class="dot pulse"></span> {t("system.restarting")}</span>
      {:else}
        <button class="secondary" onclick={() => (confirming = true)}>
          {t("system.restartAction")}
        </button>
      {/if}
    {/snippet}
  </ListRow>
</Group>

{#if device.factoryReset}
  <Group title={t("reset.zone")} tone="danger">
    <ListRow label={t("reset.title")} sub={t("reset.help")}>
      {#snippet trailing()}
        {#if resetting}
          <span class="pill"><span class="dot pulse"></span> {t("reset.running")}</span>
        {:else}
          <button class="danger" onclick={() => (resetSheet = true)}>{t("settings.reset")}</button>
        {/if}
      {/snippet}
    </ListRow>
  </Group>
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
