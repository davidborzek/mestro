<script lang="ts">
  import { device } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import {
    DEFAULT_EXTENSIONS,
    downloadAllowed,
    downloadBackup,
    encodePassword,
    inspectBackup,
    plainWarningVisible,
    suggestPassword,
    type BackupSummary,
  } from "../../lib/backup";
  import Icon from "../../components/Icon.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";
  import SwitchControl from "./controls/SwitchControl.svelte";

  // the Backup page: one file holds everything a
  // player needs to come back. Download with a password (the
  // pairing rides along only then), restore after the player has
  // validated the whole archive. The logic lives in lib/backup.ts.

  // ── download ──
  let password = $state(suggestPassword());
  let showPassword = $state(false);
  let copied = $state(false);
  let withoutPassword = $state(false);
  let extensions = $state(DEFAULT_EXTENSIONS);
  let downloading = $state(false);
  let downloadError = $state("");
  let copyFailed = $state(false);

  const canDownload = $derived(downloadAllowed(password, withoutPassword));
  const plainWarning = $derived(plainWarningVisible(withoutPassword));

  // the password field, for the copy fallback
  let passwordField = $state<HTMLInputElement | null>(null);

  async function copyPassword() {
    // the player is plain HTTP: navigator.clipboard needs a secure
    // context — fall back to selecting the field, and say so when
    // even that fails
    try {
      await navigator.clipboard.writeText(password);
      copied = true;
    } catch {
      const field = passwordField;
      field?.focus();
      field?.select();
      if (field && document.execCommand("copy")) {
        copied = true;
      } else {
        copyFailed = true;
      }
    }
    setTimeout(() => {
      copied = false;
      copyFailed = false;
    }, 2500);
  }

  async function download() {
    downloading = true;
    downloadError = "";
    try {
      const file = await downloadBackup({ password, withoutPassword, extensions });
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

  // ── restore ──
  type Phase = "idle" | "inspecting" | "confirm" | "restoring" | "restarting" | "error";

  let phase = $state<Phase>("idle");
  let file = $state<File | null>(null);
  let summary = $state<BackupSummary | null>(null);
  let restorePassword = $state("");
  let restoreError = $state("");
  let wrongPassword = $state(false);
  let percent = $state(0);

  function pick(event: Event) {
    const picked = (event.target as HTMLInputElement).files?.[0] ?? null;
    file = picked;
    summary = null;
    wrongPassword = false;
    restorePassword = "";
    restoreError = "";
    if (picked) void inspect(picked, "");
  }

  async function inspect(picked: File, withPassword: string) {
    phase = "inspecting";
    let outcome;
    try {
      outcome = await inspectBackup(picked, withPassword);
    } catch {
      // the fetch itself failed (the player gone, the network
      // down): a retryable error, not a stuck "checking"
      restoreError = t("backup.connectionLost");
      phase = "error";
      return;
    }
    if (outcome.kind === "summary") {
      summary = outcome.summary;
      phase = "confirm";
    } else if (outcome.kind === "passwordRequired") {
      // ask for the password, keep the file
      wrongPassword = false;
      phase = "confirm";
      summary = null;
    } else if (outcome.kind === "wrongPassword") {
      wrongPassword = true;
      phase = "confirm";
    } else {
      restoreError = outcome.message;
      phase = "error";
    }
  }

  const needsPassword = $derived(phase === "confirm" && summary === null && file !== null);

  async function inspectAgain() {
    if (!file) return;
    await inspect(file, restorePassword);
  }

  // XHR, not fetch: only XHR reports upload progress
  function restore() {
    if (!file || (needsPassword && !restorePassword)) return;
    phase = "restoring";
    percent = 0;
    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/backup/restore");
    if (restorePassword) {
      xhr.setRequestHeader("X-Password", encodePassword(restorePassword));
    }
    xhr.upload.onprogress = (e) => {
      if (e.lengthComputable) percent = Math.floor((e.loaded * 100) / e.total);
    };
    xhr.onload = () => {
      if (xhr.status === 200) {
        phase = "restarting";
      } else {
        restoreError = xhr.responseText || `HTTP ${xhr.status}`;
        phase = "error";
      }
    };
    xhr.onerror = () => {
      restoreError = t("backup.connectionLost");
      phase = "error";
    };
    xhr.send(file);
  }

  function formatSize(bytes: number): string {
    if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
    if (bytes >= 1_000) return `${Math.round(bytes / 1_000)} kB`;
    return `${bytes} B`;
  }

  function resetPicker() {
    file = null;
    summary = null;
    restoreError = "";
    wrongPassword = false;
    phase = "idle";
  }

  // the summary's date, localized (the manifest carries RFC 3339)
  const createdLabel = $derived(
    summary
      ? (() => {
          const date = new Date(summary.created);
          return Number.isNaN(date.getTime())
            ? summary.created
            : date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
        })()
      : "",
  );
</script>

{#if device.backup}
  <Group title={t("backup.downloadTitle")}>
    <div class="block">
      <div class="password">
        <input
          bind:this={passwordField}
          type={showPassword ? "text" : "password"}
          bind:value={password}
          aria-label={t("backup.password")}
          autocomplete="off"
        />
        <button class="secondary" onclick={() => (showPassword = !showPassword)}>
          {showPassword ? t("backup.hide") : t("backup.show")}
        </button>
        <button class="secondary" onclick={copyPassword}>
          {copied ? t("backup.copied") : t("backup.copy")}
        </button>
      </div>
      <p class="help">{t("backup.passwordHint")}</p>
      {#if copyFailed}
        <div class="err"><Icon name="alert" size={16} /> {t("backup.copyFallback")}</div>
      {/if}
    </div>
    <ListRow label={t("backup.extensions")} chevron={false}>
      {#snippet trailing()}
        <SwitchControl
          label={t("backup.extensions")}
          value={extensions}
          onchange={(next) => (extensions = next)}
        />
      {/snippet}
    </ListRow>
    <ListRow label={t("backup.withoutPassword")} chevron={false}>
      {#snippet trailing()}
        <SwitchControl
          label={t("backup.withoutPassword")}
          value={withoutPassword}
          onchange={(next) => (withoutPassword = next)}
        />
      {/snippet}
    </ListRow>
    {#if plainWarning}
      <div class="block">
        <div class="warn"><Icon name="alert" size={16} /> {t("backup.plainWarning")}</div>
      </div>
    {/if}
    <div class="block">
      {#if downloading}
        <span class="pill"><span class="dot pulse"></span> {t("backup.downloading")}</span>
      {:else}
        <button class="primary" disabled={!canDownload} onclick={download}>
          {t("backup.download")}
        </button>
      {/if}
      {#if downloadError}
        <div class="err">
          <Icon name="alert" size={16} />
          {t("backup.downloadFailed", { reason: downloadError })}
        </div>
        {#if extensions && downloadError.includes("too large")}
          <div class="warn">
            <Icon name="alert" size={16} />
            {t("backup.tooLargeHint")}
          </div>
        {/if}
      {/if}
    </div>
  </Group>

  <Group title={t("backup.restoreTitle")}>
    {#if phase === "idle" || phase === "error"}
      <label class="picker">
        <input class="file" type="file" onchange={pick} aria-label={t("backup.pickFile")} />
        <ListRow label={t("backup.fromFile")} sub={file ? file.name : t("backup.fromFileHelp")}>
          {#snippet trailing()}
            <span class="choose"><Icon name="upload" size={18} /> {t("backup.pickFile")}</span>
          {/snippet}
        </ListRow>
      </label>
      {#if phase === "error"}
        <div class="block">
          <div class="err">
            <Icon name="alert" size={16} />
            {t("backup.restoreFailed", { reason: restoreError })}
          </div>
          <div class="actions">
            {#if file}
              <button
                class="primary"
                onclick={() => {
                  const retry = file;
                  if (retry) void inspect(retry, "");
                }}
              >
                {t("backup.retry")}
              </button>
            {/if}
            <button class="secondary" onclick={resetPicker}>{t("backup.anotherFile")}</button>
          </div>
        </div>
      {/if}
    {:else if phase === "inspecting"}
      <div class="block">
        <span class="pill"><span class="dot pulse"></span> {t("backup.inspecting")}</span>
      </div>
    {:else if phase === "confirm"}
      {#if needsPassword}
        <div class="block">
          {#if wrongPassword}
            <div class="err"><Icon name="alert" size={16} /> {t("backup.wrongPassword")}</div>
          {/if}
          <div class="password">
            <input
              type="password"
              bind:value={restorePassword}
              aria-label={t("backup.password")}
              autocomplete="off"
            />
            <button class="primary" disabled={!restorePassword} onclick={inspectAgain}>
              {t("backup.check")}
            </button>
          </div>
        </div>
      {:else if summary}
        <ListRow label={t("backup.summaryDate")} chevron={false}>
          {#snippet trailing()}<span class="val">{createdLabel}</span>{/snippet}
        </ListRow>
        <ListRow label={t("backup.summaryVersion")} chevron={false}>
          {#snippet trailing()}<span class="val">{summary?.mestro}</span>{/snippet}
        </ListRow>
        <ListRow label={t("backup.summaryFiles")} chevron={false}>
          {#snippet trailing()}<span class="val">{summary?.files}</span>{/snippet}
        </ListRow>
        <ListRow label={t("backup.summarySize")} chevron={false}>
          {#snippet trailing()}<span class="val">{formatSize(summary?.bytes ?? 0)}</span>{/snippet}
        </ListRow>
        {#if summary.extensions}
          <ListRow label={t("backup.extensionsIn")} chevron={false} />
        {/if}
        <div class="block">
          <p class="help">{t("backup.replaceHint")}</p>
          <button class="primary" onclick={restore}>{t("backup.confirm")}</button>
        </div>
      {/if}
    {:else if phase === "restoring"}
      <div class="block">
        <p class="help">{t("backup.restoring", { percent: String(percent) })}</p>
        <progress max="100" value={percent}></progress>
      </div>
    {:else if phase === "restarting"}
      <div class="block">
        <span class="pill"><span class="dot pulse"></span> {t("backup.restarting")}</span>
      </div>
    {/if}
  </Group>
{/if}

<style>
  .block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-3) 14px;
  }
  .help {
    font: var(--t-small);
    color: var(--mute);
  }
  /* on a narrow phone the buttons drop below the field instead of
     squeezing it to nothing */
  .password {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .password input {
    flex: 1 1 180px;
    min-width: 0;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    letter-spacing: 0.04em;
  }
  .password button {
    flex: 0 0 auto;
  }
  .warn,
  .err {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font: var(--t-small);
    color: var(--danger);
  }
  .warn {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-10);
    background: var(--danger-soft);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .picker {
    display: block;
    cursor: pointer;
  }
  .picker:focus-within {
    background: var(--hover);
  }
  .file {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  .choose {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 6px var(--sp-3);
    border-radius: var(--r-10);
    background: var(--surface-2);
    font: var(--t-small);
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
  }
  .val {
    font: var(--t-body);
    color: var(--dim);
    text-align: right;
    overflow-wrap: anywhere;
  }
  progress {
    width: 100%;
    accent-color: var(--accent);
  }
</style>
