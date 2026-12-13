<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { wifiFacts } from "../../lib/systemFacts.svelte";
  import { navigate } from "../../lib/router.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import TimezonePicker from "./TimezonePicker.svelte";

  // Network & time: the wifi network the player is on (changing it is
  // the /setup/wifi flow) and the timezone it runs in
</script>

<Group title={t("system.network")}>
  {#if device.wifi}
    <ListRow label={t("wifi.title")} sub={wifiFacts.ssid} onclick={() => navigate("/setup/wifi")}>
      {#snippet trailing()}<span class="action">{t("wifi.change")}</span>{/snippet}
    </ListRow>
  {/if}
  {#if device.timezone}
    <TimezonePicker />
  {/if}
</Group>

<style>
  .action {
    font: var(--t-small);
    font-weight: 600;
    color: var(--accent-live);
    white-space: nowrap;
  }
</style>
