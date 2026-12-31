<script lang="ts">
  import { readPath } from "../../lib/settingsSchema";
  import { providerStatusText, setField, settingsStore } from "../../lib/settings.svelte";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { refreshDevice, socket } from "../../lib/connection.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import Sheet from "../../components/Sheet.svelte";
  import ConfirmSheet from "../../components/ConfirmSheet.svelte";
  import MaUrlField from "../../components/ma/MaUrlField.svelte";
  import MaLoginForm from "../../components/ma/MaLoginForm.svelte";
  import MaPlayerList from "../../components/ma/MaPlayerList.svelte";
  import { needsLogin, normalizeMaUrl } from "../../lib/maConnection";
  import type { Player, ProbeData } from "../../lib/protocol";

  // the hand-built Music Assistant section: the wizard's flow as
  // inline edits on the live settings. The schema carries no
  // music-assistant fields — the connection is not a plain
  // settings vocabulary — and the token never crosses the wire,
  // only `token-set` does.

  const url = $derived(String(readPath(settingsStore.state?.config, "music-assistant.url") ?? ""));
  const player = $derived(
    String(readPath(settingsStore.state?.config, "music-assistant.player") ?? ""),
  );
  const tokenSet = $derived(
    readPath(settingsStore.state?.config, "music-assistant.token-set") === true,
  );
  const providerStatus = $derived(settingsStore.state?.provider_status ?? "");
  const connected = $derived(remoteState.connected);
  // the device relays the provider's English error verbatim —
  // the known lead-ins get a localized form (see maConnection)
  const providerDetail = $derived(providerStatusText(providerStatus));

  let editing = $state(false);
  let loginOpen = $state(false);
  let editUrl = $state("");
  let probe = $state<ProbeData | null>(null);
  let probing = $state(false);
  let busy = $state(false);
  let error = $state("");

  let username = $state("");
  let password = $state("");
  let manualToken = $state("");
  let manualMode = $state(false);

  // the form's target: the URL being edited, else the stored one
  const loginUrl = $derived(editing ? normalizeMaUrl(editUrl) : url);

  function reason(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  function startEdit(): void {
    editUrl = url;
    probe = null;
    error = "";
    editing = true;
    loginOpen = false;
  }

  function startLogin(): void {
    username = "";
    password = "";
    manualToken = "";
    manualMode = false;
    probe = null;
    error = "";
    loginOpen = true;
    editing = false;
  }

  function closeForms(): void {
    editing = false;
    loginOpen = false;
    probe = null;
    error = "";
    manualMode = false;
  }

  async function check(): Promise<void> {
    if (!editUrl.trim() || probing) return;
    probing = true;
    error = "";
    try {
      probe = await socket.send<ProbeData>({
        op: "ma",
        action: "probe",
        url: normalizeMaUrl(editUrl),
      });
    } catch (e) {
      probe = null;
      error = reason(e);
    } finally {
      probing = false;
    }
    if (!probe) return;
    if (needsLogin(probe)) {
      loginOpen = true;
    } else {
      // a no-login server rewires on the url write alone
      await setField("music-assistant.url", normalizeMaUrl(editUrl));
      editing = false;
    }
  }

  async function doLogin(): Promise<void> {
    busy = true;
    error = "";
    try {
      // the op stores url AND token (a failed write stops halfway)
      await socket.send({
        op: "ma",
        action: "login",
        url: loginUrl,
        username,
        password,
      });
      password = "";
      username = "";
      manualToken = "";
      manualMode = false;
      loginOpen = false;
      editing = false;
      probe = null;
    } catch (e) {
      error = reason(e);
    } finally {
      busy = false;
    }
  }

  async function saveManualToken(): Promise<void> {
    busy = true;
    error = "";
    try {
      await setField("music-assistant.url", loginUrl);
      await setField("music-assistant.token", manualToken.trim());
      manualToken = "";
      manualMode = false;
      loginOpen = false;
      editing = false;
      probe = null;
    } catch (e) {
      error = reason(e);
    } finally {
      busy = false;
    }
  }

  // ── the player picker ──

  let pickerOpen = $state(false);
  let players = $state<Player[]>([]);
  let loading = $state(false);

  // the sheet's list does not outlive an open — players change
  // server-side and the url may have changed underneath
  $effect(() => {
    if (!pickerOpen) players = [];
  });

  async function openPicker(): Promise<void> {
    pickerOpen = true;
    if (loading) return;
    loading = true;
    error = "";
    try {
      // the stored token rides along for the stored server
      players = await socket.send<Player[]>({ op: "ma", action: "players", url });
    } catch (e) {
      error = reason(e);
      pickerOpen = false;
    } finally {
      loading = false;
    }
  }

  async function pick(name: string): Promise<void> {
    pickerOpen = false;
    await setField("music-assistant.player", name);
  }

  // ── the danger zone ──

  let confirming = $state(false);

  async function disconnect(): Promise<void> {
    // "" on all three: the kiosk returns to first run and the app
    // swaps to the setup flow
    await setField("music-assistant.url", "");
    await setField("music-assistant.token", "");
    await setField("music-assistant.player", "");
    await refreshDevice();
  }
</script>

{#snippet loginBlock()}
  <div class="block">
    <MaLoginForm
      bind:username
      bind:password
      bind:manualToken
      bind:manualMode
      {busy}
      maUrl={loginUrl}
      onlogin={() => void doLogin()}
      onsavetoken={() => void saveManualToken()}
    />
    <div class="block-actions">
      <button class="action" onclick={closeForms}>{t("common.cancel")}</button>
      <button
        class="action strong"
        disabled={busy || !username || !password}
        onclick={() => void doLogin()}
      >
        {t("login.submit")}
      </button>
    </div>
    <button class="textlink" onclick={() => (manualMode = !manualMode)}>
      {manualMode ? t("login.manualHide") : t("ma.tokenInstead")}
    </button>
  </div>
{/snippet}

<!-- one row grammar: label over value on the left, one action at
     the right edge (a bordered pill), the state as text with a dot -->
<section class="card">
  <div class="row">
    <div class="stack">
      <span class="label">{t("ma.status")}</span>
      <span class="state" class:ok={connected} class:bad={!connected}>
        <span class="dot" aria-hidden="true"></span>
        {connected ? t("ma.connected") : t("ma.disconnected")}
      </span>
    </div>
  </div>
  {#if providerDetail && !connected}
    <p class="detail">{providerDetail}</p>
  {/if}

  {#if editing}
    <!-- editing replaces the row in place: the field holds the value -->
    <div class="block">
      <MaUrlField bind:url={editUrl} bind:probe {probing} oncheck={() => void check()} />
      <div class="block-actions">
        <button class="action" onclick={closeForms}>{t("common.cancel")}</button>
        <button
          class="action strong"
          disabled={!editUrl.trim() || probing}
          onclick={() => void check()}
        >
          {probing ? t("url.checking") : t("ma.check")}
        </button>
      </div>
      {#if loginOpen}
        {@render loginBlock()}
      {/if}
    </div>
  {:else}
    <div class="row">
      <div class="stack">
        <span class="label">{t("ma.server")}</span>
        <span class="value">{url || "—"}</span>
      </div>
      <button class="action" onclick={startEdit}>{t("ma.change")}</button>
    </div>
  {/if}

  <div class="row">
    <div class="stack">
      <span class="label">{t("ma.player")}</span>
      <span class="value">{player || t("ma.auto")}</span>
    </div>
    <button class="action" disabled={!url} onclick={() => void openPicker()}>
      {t("ma.change")}
    </button>
  </div>

  <div class="row">
    <div class="stack">
      <span class="label">{t("ma.login")}</span>
      <span class="value">{tokenSet ? t("ma.signedIn") : t("ma.noToken")}</span>
    </div>
    <button class="action" onclick={startLogin}>{t("ma.relogin")}</button>
  </div>
  {#if loginOpen && !editing}
    {@render loginBlock()}
  {/if}
</section>

{#if error}
  <div class="err" role="alert"><Icon name="alert" size={16} /> {error}</div>
{/if}

<!-- the same danger zone as on the restart page -->
<section class="card dangerzone">
  <h2 class="zone">{t("reset.zone")}</h2>
  <p class="zone-hint">{t("ma.zoneHint")}</p>
  <button class="danger" onclick={() => (confirming = true)}>
    <Icon name="close" size={20} />
    {t("ma.disconnect")}
  </button>
</section>

<Sheet bind:open={pickerOpen} title={t("ma.pick")}>
  <MaPlayerList
    {players}
    busy={loading}
    autoLabel={t("ma.auto")}
    active={player}
    onpick={(name) => void pick(name)}
  />
</Sheet>

<ConfirmSheet
  bind:open={confirming}
  title={t("ma.disconnect")}
  message={t("ma.disconnectConfirm")}
  confirmLabel={t("ma.disconnect")}
  danger
  onconfirm={() => void disconnect()}
/>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 56px;
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--hairline);
  }
  .row:first-child {
    border-top: 0;
    padding-top: 0;
    min-height: 0;
  }
  .stack {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    font-size: 13px;
    color: var(--mute);
  }
  .value {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: 15px;
    font-weight: 600;
  }
  .state .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
    flex: none;
  }
  .state.ok {
    color: var(--ok);
  }
  .state.bad {
    color: var(--danger);
  }
  .detail {
    font-size: 13px;
    line-height: 1.5;
    color: var(--danger);
    overflow-wrap: anywhere;
  }
  /* the row action: one shape for every row */
  .action {
    flex: 0 0 auto;
    min-height: 36px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--hairline);
    border-radius: 18px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
  }
  @media (hover: hover) {
    .action:hover:not(:disabled) {
      background: var(--pill);
    }
  }
  .action:disabled {
    opacity: 0.45;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-3) 0;
    border-top: 1px solid var(--hairline);
  }
  /* the field's own caption in the row label's style */
  .block :global(label.f) {
    font-size: 13px;
    letter-spacing: 0;
    text-transform: none;
  }
  .block-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  /* the confirming action of a form: the row pill, filled */
  .action.strong {
    background: var(--accent-live);
    border-color: var(--accent-live);
    color: var(--accent-ink);
  }
  .action.strong:disabled {
    background: var(--pill);
    border-color: var(--hairline);
    color: var(--mute);
    opacity: 1;
  }
  .textlink {
    min-height: 44px;
    font-size: 14px;
    font-weight: 600;
    color: var(--accent-live);
    text-align: center;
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
  /* the danger action: the row pill's shape, in red */
  .danger {
    align-self: flex-start;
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
</style>
