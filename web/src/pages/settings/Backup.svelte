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
  import IconButton from "../../components/IconButton.svelte";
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
  <section class="card">
    <h2 class="titled"><Icon name="archive" size={18} /> {t("backup.section")}</h2>
    <p>{t("backup.passwordHint")}</p>
    <div class="password">
      <input
        bind:this={passwordField}
        type={showPassword ? "text" : "password"}
        bind:value={password}
        aria-label={t("backup.password")}
        autocomplete="off"
      />
      <!-- icon buttons inside the field's right edge -->
      <div class="field-actions">
        <IconButton
          icon={showPassword ? "eyeOff" : "eye"}
          label={showPassword ? t("backup.hide") : t("backup.show")}
          size={20}
          tone="mute"
          onclick={() => (showPassword = !showPassword)}
        />
        <IconButton
          icon={copied ? "check" : "copy"}
          label={copied ? t("backup.copied") : t("backup.copy")}
          size={20}
          tone={copied ? "accent" : "mute"}
          onclick={copyPassword}
        />
      </div>
    </div>
    {#if copyFailed}
      <div class="err"><Icon name="alert" size={16} /> {t("backup.copyFallback")}</div>
    {/if}
    <div class="toggle">
      <span>{t("backup.withoutPassword")}</span>
      <SwitchControl
        label={t("backup.withoutPassword")}
        value={withoutPassword}
        onchange={(on) => (withoutPassword = on)}
      />
    </div>
    {#if plainWarning}
      <div class="warn"><Icon name="alert" size={16} /> {t("backup.plainWarning")}</div>
    {/if}
    <div class="toggle">
      <span>{t("backup.extensions")}</span>
      <SwitchControl
        label={t("backup.extensions")}
        value={extensions}
        onchange={(on) => (extensions = on)}
      />
    </div>
    {#if downloading}
      <span class="pill"><span class="dot pulse"></span> {t("backup.downloading")}</span>
    {:else}
      <button class="primary" disabled={!canDownload} onclick={download}>
        <Icon name="download" size={20} />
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
  </section>

  <section class="card">
    <h2 class="titled"><Icon name="upload" size={18} /> {t("backup.restoreTitle")}</h2>
    <p>{t("backup.restoreHint")}</p>
    {#if phase === "idle" || phase === "error"}
      <label class="picker">
        <input class="file" type="file" onchange={pick} aria-label={t("backup.pickFile")} />
        <span class="choose"><Icon name="upload" size={20} /> {t("backup.pickFile")}</span>
        {#if file}
          <span class="picked"><strong class="name">{file.name}</strong></span>
        {/if}
      </label>
      {#if phase === "error"}
        <div class="err">
          <Icon name="alert" size={16} />
          {t("backup.restoreFailed", { reason: restoreError })}
        </div>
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
        <button class="ghost" onclick={resetPicker}>{t("backup.anotherFile")}</button>
      {/if}
    {:else if phase === "inspecting"}
      <span class="pill"><span class="dot pulse"></span> {t("backup.inspecting")}</span>
    {:else if phase === "confirm"}
      {#if needsPassword}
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
      {:else if summary}
        <dl class="summary">
          <div class="line">
            <dt>{t("backup.summaryDate")}</dt>
            <dd>{createdLabel}</dd>
          </div>
          <div class="line">
            <dt>{t("backup.summaryVersion")}</dt>
            <dd>{summary.mestro}</dd>
          </div>
          <div class="line">
            <dt>{t("backup.summaryFiles")}</dt>
            <dd>{summary.files}</dd>
          </div>
          <div class="line">
            <dt>{t("backup.summarySize")}</dt>
            <dd>{formatSize(summary.bytes)}</dd>
          </div>
          {#if summary.extensions}
            <div class="line">
              <dt></dt>
              <dd>{t("backup.extensionsIn")}</dd>
            </div>
          {/if}
        </dl>
        <p>{t("backup.replaceHint")}</p>
        <button class="primary" onclick={restore}>{t("backup.confirm")}</button>
      {/if}
    {:else if phase === "restoring"}
      <p>{t("backup.restoring", { percent: String(percent) })}</p>
      <progress max="100" value={percent}></progress>
    {:else if phase === "restarting"}
      <span class="pill"><span class="dot pulse"></span> {t("backup.restarting")}</span>
    {/if}
  </section>
{/if}

<style>
  /* on a narrow phone the buttons drop below the field instead of
     squeezing it to nothing */
  .password {
    position: relative;
  }
  .password input {
    width: 100%;
    padding-right: 96px;
    font-variant-numeric: tabular-nums;
  }
  .field-actions {
    position: absolute;
    top: 50%;
    right: 2px;
    transform: translateY(-50%);
    display: flex;
  }
  /* same as the reset sheet's: the global input rule (full width,
     48px) must not stretch a checkbox */
  /* label left, switch right: the settings rows' grammar */
  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 48px;
    font-size: 15px;
    color: var(--text);
  }
  .warn,
  .err {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-14);
    font-size: 14px;
  }
  .warn {
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    color: var(--danger);
  }
  .err {
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    color: var(--danger);
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .file {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  .choose {
    align-self: flex-start;
    min-height: 44px;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 0 var(--sp-4);
    border: 1px solid var(--hairline);
    border-radius: var(--r-14);
    color: var(--text);
    font-size: 15px;
    font-weight: 600;
    cursor: pointer;
    transition: border-color var(--t-press) var(--ease);
  }
  .picker:focus-within .choose {
    border-color: var(--accent-live);
  }
  .picked {
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .summary {
    display: flex;
    flex-direction: column;
  }
  .summary .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 36px;
  }
  .summary dt {
    font-size: 15px;
    color: var(--dim);
  }
  .summary dd {
    font-size: 15px;
    font-weight: 600;
    text-align: right;
    overflow-wrap: anywhere;
  }
  progress {
    width: 100%;
    accent-color: var(--accent);
  }
</style>
