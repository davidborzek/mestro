<script lang="ts">
  import { onMount } from "svelte";
  import { socket } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import {
    addSshKey,
    fetchSshStatus,
    keyTypeName,
    looksLikeKeyLine,
    removeSshKey,
    setSshEnabled,
    shortFingerprint,
    type SshKeyInfo,
    type SshSend,
    type SshStatusData,
  } from "../../lib/ssh";
  import Icon from "../../components/Icon.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import SwitchControl from "./controls/SwitchControl.svelte";
  import ConfirmSheet from "../../components/ConfirmSheet.svelte";

  // the SSH card of the Advanced page: the switch and the
  // authorized-keys list of the player (feature `ssh` on the
  // device, capability-gated in Advanced). The logic lives in
  // lib/ssh.ts, the file and switch semantics on the device.

  const send: SshSend = (request) => socket.send(request);

  let status = $state<SshStatusData | null>(null);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state("");
  let adding = $state(false);
  let newKey = $state("");
  let invalidKey = $state(false);
  let removing = $state<SshKeyInfo | null>(null);
  let confirmOpen = $state(false);

  // where the phone reaches the player: the address it is
  // connected to right now
  const host = $derived(location.hostname);

  const switchOn = $derived(status?.enabled ?? false);
  const notRunning = $derived(loaded && (status?.enabled ?? false) && !status?.running);

  async function refresh() {
    try {
      status = await fetchSshStatus(send);
      error = "";
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      loaded = true;
    }
  }

  // one op at a time — the writes are atomic on the device, but
  // the list must not flicker between two replies
  async function run(op: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await op();
      await refresh();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = false;
    }
  }

  function toggle(on: boolean) {
    void run(() => setSshEnabled(send, on));
  }

  function add() {
    const key = newKey.trim();
    if (!key) return;
    invalidKey = !looksLikeKeyLine(key);
    if (invalidKey) return;
    adding = true;
    void run(async () => {
      await addSshKey(send, key);
      newKey = "";
      invalidKey = false;
    }).finally(() => (adding = false));
  }

  // the last key takes SSH down with it: the sheet says so
  const removingLast = $derived(
    removing !== null && status !== null && status.enabled && status.keys.length === 1,
  );

  function remove() {
    const key = removing;
    removing = null;
    if (!key) return;
    void run(() => removeSshKey(send, key.fingerprint));
  }

  onMount(() => {
    void refresh();
  });
</script>

<section class="card">
  <h2 class="titled"><Icon name="lock" size={18} /> {t("ssh.section")}</h2>
  <p>{t("ssh.lead")}</p>
  {#if !loaded}
    <span class="pill"><span class="dot pulse"></span> {t("app.loading")}</span>
  {:else}
    <div class="toggle">
      <span>{t("ssh.switch")}</span>
      <SwitchControl label={t("ssh.switch")} value={switchOn} disabled={busy} onchange={toggle} />
    </div>
    {#if notRunning}
      <div class="warn"><Icon name="alert" size={16} /> {t("ssh.notRunning")}</div>
    {/if}
    {#if status && status.keys.length > 0}
      <ul class="keys">
        {#each status.keys as key (key.fingerprint)}
          <li class="key">
            <span class="meta">
              <span class="name">{key.comment || key.type}</span>
              <span class="fingerprint">
                {keyTypeName(key.type)} · SHA256:{shortFingerprint(key.fingerprint)}
              </span>
            </span>
            <IconButton
              icon="close"
              label={t("ssh.remove")}
              size={20}
              tone="mute"
              onclick={() => {
                removing = key;
                confirmOpen = true;
              }}
            />
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">{t("ssh.empty")}</p>
    {/if}
    {#if status && status.unknown_lines > 0}
      <p class="muted">{t("ssh.unknownLines", { count: String(status.unknown_lines) })}</p>
    {/if}
    <label class="add">
      <textarea
        rows="2"
        bind:value={newKey}
        aria-label={t("ssh.addTitle")}
        placeholder="ssh-ed25519 AAAAC3… user@example"
        onkeydown={(event) => {
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            add();
          }
        }}></textarea>
      <button class="action strong" disabled={busy || adding || !newKey.trim()} onclick={add}>
        <Icon name="plus" size={20} />
        {adding ? t("ssh.adding") : t("ssh.add")}
      </button>
    </label>
    {#if invalidKey}
      <div class="warn"><Icon name="alert" size={16} /> {t("ssh.invalid")}</div>
    {/if}
    {#if error}
      <div class="err"><Icon name="alert" size={16} /> {t("ssh.failed", { reason: error })}</div>
    {/if}
    <p class="hint">{t("ssh.hint", { host })}</p>
  {/if}
</section>

<ConfirmSheet
  bind:open={confirmOpen}
  title={t("ssh.removeTitle")}
  message={t(removingLast ? "ssh.removeLastMessage" : "ssh.removeMessage", {
    fingerprint: removing ? shortFingerprint(removing.fingerprint) : "",
  })}
  confirmLabel={t("ssh.remove")}
  danger={true}
  onconfirm={remove}
/>

<style>
  .toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 48px;
    font-size: 15px;
    color: var(--text);
  }
  .keys {
    display: flex;
    flex-direction: column;
    padding: 0;
    margin: 0;
    list-style: none;
  }
  .key {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-height: 48px;
    border-top: 1px solid var(--hairline);
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .fingerprint {
    font-size: 12px;
    font-family: ui-monospace, monospace;
    color: var(--mute);
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  /* the row pill of the other forms, filled: the confirming action */
  .action {
    align-self: flex-end;
    min-height: 36px;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    padding: 0 var(--sp-4);
    border-radius: 18px;
    font-size: 14px;
    font-weight: 600;
  }
  .action.strong {
    background: var(--accent-live);
    color: var(--accent-ink);
  }
  .action.strong:disabled {
    background: var(--pill);
    color: var(--mute);
  }
  .add textarea {
    font-size: 13px;
    font-family: ui-monospace, monospace;
    line-height: 1.5;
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
  .hint {
    margin-top: var(--sp-2);
    font-size: 13px;
    color: var(--dim);
  }
  .muted {
    font-size: 14px;
    color: var(--dim);
  }
</style>
