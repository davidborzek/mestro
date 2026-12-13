<script lang="ts">
  import { connection, device } from "../../lib/connection.svelte";
  import { diagnostics } from "../../lib/diagnostics.svelte";
  import { downloadDiagnostics } from "../../lib/diagnosticsDownload";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import Icon from "../../components/Icon.svelte";

  // Diagnostics: who this player is, the bug-report file and the live
  // connection numbers (raw, no i18n: a latency reading is the same in
  // every language)

  const playerName = $derived(remoteState.player.name || device.configPlayer);

  let downloading = $state(false);
  let downloadError = $state("");

  const keepalive = $derived(
    diagnostics.keepaliveMs === null ? "—" : `${diagnostics.keepaliveMs} ms`,
  );
  const commandLines = $derived(
    diagnostics.commands.map(
      (command) =>
        `${command.label}: reply ${command.replyMs ?? "…"} ms · push ${command.confirmMs ?? "…"} ms${command.error ? ` · ${command.error}` : ""}`,
    ),
  );

  // the bug-report file: the player collects it, the browser saves it
  async function downloadReport() {
    downloading = true;
    downloadError = "";
    try {
      const file = await downloadDiagnostics();
      const url = URL.createObjectURL(file.blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = file.name;
      link.click();
      URL.revokeObjectURL(url);
    } catch (error) {
      downloadError = error instanceof Error ? error.message : String(error);
    } finally {
      downloading = false;
    }
  }
</script>

<Group title={t("info.player")}>
  <ListRow label={t("info.version")}>
    {#snippet trailing()}<span class="val">{device.version}</span>{/snippet}
  </ListRow>
  {#if playerName}
    <ListRow label={t("info.player")}>
      {#snippet trailing()}<span class="val">{playerName}</span>{/snippet}
    </ListRow>
  {/if}
</Group>

<Group title={t("info.diag")} help={t("info.diagDownloadHelp")}>
  <div class="action">
    <button class="secondary" disabled={downloading} onclick={() => void downloadReport()}>
      <Icon name="download" size={18} />
      {downloading ? t("info.diagDownloading") : t("info.diagDownload")}
    </button>
  </div>
  {#if downloadError}
    <div class="err" role="alert">
      <Icon name="alert" size={16} />
      {t("info.diagDownloadFailed", { reason: downloadError })}
    </div>
  {/if}
</Group>

<Group title={t("diag.live")}>
  <ListRow label={t("info.diagSocket")}>
    {#snippet trailing()}<span class="val">{connection.status}</span>{/snippet}
  </ListRow>
  <ListRow label={t("info.diagReconnects")}>
    {#snippet trailing()}<span class="val">{diagnostics.reconnects}</span>{/snippet}
  </ListRow>
  <ListRow label={t("info.diagKeepalive")}>
    {#snippet trailing()}<span class="val">{keepalive}</span>{/snippet}
  </ListRow>
  <div class="commands">
    {#if commandLines.length > 0}
      <pre>{commandLines.join("\n")}</pre>
    {:else}
      <p>{t("info.diagNoCommands")}</p>
    {/if}
  </div>
</Group>

<style>
  .action {
    padding: var(--sp-3) 14px;
  }
  .err {
    padding: 0 14px var(--sp-3);
  }
  .val {
    font: var(--t-body);
    color: var(--dim);
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .commands {
    padding: var(--sp-3) 14px;
  }
  pre {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 12px;
    line-height: 1.6;
    color: var(--dim);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .commands p {
    font: var(--t-small);
    color: var(--mute);
  }
</style>
