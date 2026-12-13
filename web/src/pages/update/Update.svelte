<script lang="ts">
  import { device, socket } from "../../lib/connection.svelte";
  import type { HelloData } from "../../lib/protocol";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import Group from "../../components/Group.svelte";
  import ListRow from "../../components/ListRow.svelte";

  type Phase = "idle" | "uploading" | "rebooting" | "done" | "error";

  let phase = $state<Phase>("idle");
  let file = $state<File | null>(null);
  let percent = $state(0);
  let reason = $state("");
  let newVersion = $state("");

  function pick(event: Event) {
    file = (event.target as HTMLInputElement).files?.[0] ?? null;
  }

  // image files run into megabytes — keep the unit readable
  function formatSize(bytes: number): string {
    if (bytes >= 1_000_000) return `${Math.round(bytes / 1_000_000)} MB`;
    if (bytes >= 1_000) return `${Math.round(bytes / 1_000)} kB`;
    return `${bytes} B`;
  }

  function fail(message: string) {
    reason = message;
    phase = "error";
  }

  // XHR, not fetch: only XHR reports upload progress
  function upload() {
    if (!file) return;
    phase = "uploading";
    percent = 0;
    const xhr = new XMLHttpRequest();
    // the pairing cookie rides along automatically
    xhr.open("POST", "/ota");
    xhr.upload.onprogress = (e) => {
      if (e.lengthComputable) percent = Math.floor((e.loaded * 100) / e.total);
    };
    xhr.onload = () => {
      if (xhr.status === 200) {
        phase = "rebooting";
        void waitForDevice();
      } else {
        fail(xhr.responseText || `HTTP ${xhr.status}`);
      }
    };
    xhr.onerror = () => fail("connection lost");
    xhr.send(file);
  }

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  async function hello(): Promise<HelloData | null> {
    try {
      return await Promise.race([
        socket.send<HelloData>({ op: "hello" }),
        sleep(3000).then(() => null),
      ]);
    } catch {
      return null;
    }
  }

  // the device answers until it reboots: wait for it to go down
  // first, then for it to come back. A trial boot plus its health
  // check takes ~2 min; a device that never went down did not reboot
  async function waitForDevice() {
    let wentDown = false;
    const deadline = Date.now() + 5 * 60_000;
    for (;;) {
      if (Date.now() > deadline) {
        fail(wentDown ? t("update.notBack") : t("update.notRestarted"));
        return;
      }
      await sleep(3000);
      const answer = await hello();
      if (!answer) {
        wentDown = true;
      } else if (wentDown) {
        newVersion = answer.version;
        device.version = answer.version;
        phase = "done";
        return;
      }
    }
  }
</script>

<Group title={t("update.title")}>
  <ListRow label={t("info.version")} chevron={false}>
    {#snippet trailing()}<span class="val">{device.version}</span>{/snippet}
  </ListRow>

  {#if phase === "idle" || phase === "error"}
    <label class="picker">
      <!-- the native input is invisible; the row carries it -->
      <input class="file" type="file" onchange={pick} aria-label={t("update.chooseFile")} />
      <ListRow
        label={t("update.chooseFile")}
        sub={file ? `${file.name} · ${formatSize(file.size)}` : t("update.lead")}
      >
        {#snippet trailing()}
          <span class="choose"><Icon name="upload" size={18} /></span>
        {/snippet}
      </ListRow>
    </label>
    <div class="block">
      {#if phase === "error"}
        <div class="err"><Icon name="alert" size={16} /> {t("update.error", { reason })}</div>
      {/if}
      <button class="primary" disabled={!file} onclick={upload}>
        {phase === "error" ? t("update.retry") : t("update.start")}
      </button>
    </div>
  {:else if phase === "uploading"}
    <div class="block">
      <p class="help">{t("update.uploading", { percent: String(percent) })}</p>
      <progress max="100" value={percent}></progress>
      <p class="help">{t("update.keepOpen")}</p>
    </div>
  {:else if phase === "rebooting"}
    <div class="block">
      <div class="pill"><span class="dot pulse"></span> {t("update.rebooting")}</div>
    </div>
  {:else}
    <div class="block">
      <div class="pill ok">
        <span class="dot"></span>
        {t("update.done", { version: newVersion })}
      </div>
    </div>
  {/if}
</Group>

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
  .err {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font: var(--t-small);
    color: var(--danger);
  }
  .val {
    font: var(--t-body);
    color: var(--dim);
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
    display: inline-grid;
    place-items: center;
    width: 36px;
    height: 32px;
    border-radius: var(--r-10);
    background: var(--surface-2);
    color: var(--text);
  }
  progress {
    width: 100%;
    accent-color: var(--accent);
  }
</style>
