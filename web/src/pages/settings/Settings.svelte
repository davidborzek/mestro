<script lang="ts">
  import { onMount } from "svelte";
  import { layout } from "../../lib/layout.svelte";
  import {
    caps,
    fieldValue,
    loadSettings,
    pageFacts,
    providerStatusText,
    sectionTitle,
    sectionTitleOf,
    settingsStore,
    skinLabel,
    skinOf,
    startSettingsFeed,
    valueTexts,
    visibleField,
  } from "../../lib/settings.svelte";
  import { maSummary } from "../../lib/maConnection";
  import { currentOutput } from "../../lib/audio";
  import { audioOutputs, refreshAudioOutputs } from "../../lib/audioOutputs.svelte";
  import {
    openPage,
    pageFixedBlocks,
    pageSchemaSections,
    settingsGroups,
    type FixedBlock,
    type SettingsGroup,
    type SettingsPage,
  } from "../../lib/settingsPages";
  import { startSystemFacts, wifiFacts } from "../../lib/systemFacts.svelte";
  import {
    readPath,
    sectionSummary,
    sectionVisible,
    standbySummary,
    subsetSummary,
  } from "../../lib/settingsSchema";
  import { remoteState } from "../../lib/remoteState.svelte";
  import { device } from "../../lib/connection.svelte";
  import { navigate, route, scrollable } from "../../lib/router.svelte";
  import { browserOverride, setBrowserOverride, t, type Key } from "../../lib/i18n.svelte";
  import type { Field, Section } from "../../lib/protocol";
  import Icon from "../../components/Icon.svelte";
  import Link from "../../components/Link.svelte";
  import Sheet from "../../components/Sheet.svelte";
  import FieldRow from "./controls/FieldRow.svelte";
  import About from "./About.svelte";
  import Diagnostics from "./Diagnostics.svelte";
  import Ssh from "./Ssh.svelte";
  import Audio from "./Audio.svelte";
  import Backup from "./Backup.svelte";
  import Connection from "./Connection.svelte";
  import Restart from "./Restart.svelte";
  import TimezonePicker from "./TimezonePicker.svelte";
  import Update from "../update/Update.svelte";
  import Wifi from "./Wifi.svelte";

  // the device settings: groups of pages (icon + current-value
  // summary) and each page's fields or fixed component. Phones
  // push the detail, wide landscape keeps two panes. The open
  // page (and a VU skin's options) live in the URL.

  const twoPane = $derived(layout.shape === "D");

  const schemaSection = (id: string): Section | null =>
    settingsStore.schema?.sections.find((candidate) => candidate.id === id) ?? null;
  const sectionVisibleById = (id: string): boolean => {
    const section = schemaSection(id);
    return section !== null && sectionVisible(section, fieldValue, caps());
  };

  const groups = $derived(settingsGroups(pageFacts(), sectionVisibleById));

  const selectedPage = $derived(openPage(route.section, pageFacts(), sectionVisibleById));
  // wide landscape: no (or an unknown) section opens the first page
  const shownPage = $derived(
    twoPane ? (selectedPage ?? groups[0]?.pages[0] ?? null) : selectedPage,
  );

  const texts = $derived(valueTexts());

  // a page's plain summary: the row's right-hand value. The
  // schema pages summarize their first section; a few pages say
  // something more useful.
  const connectionSummary = $derived.by(() => {
    if (!settingsStore.state) return "";
    return maSummary(
      {
        connected: remoteState.connected,
        player: String(readPath(settingsStore.state.config, "music-assistant.player") ?? ""),
        providerStatus: providerStatusText(settingsStore.state.provider_status),
      },
      { connected: t("ma.connected"), notConnected: t("ma.disconnected") },
    );
  });

  // the System row's summary names its blocks
  const SYSTEM_BLOCK_NAMES: Partial<Record<FixedBlock, Key>> = {
    update: "settings.page.update",
    backup: "backup.section",
    ssh: "ssh.section",
    restart: "system.restartTitle",
  };

  function pageSummary(page: SettingsPage): string {
    switch (page.id) {
      case "audio":
        return currentOutput(audioOutputs.outputs)?.name ?? "";
      case "connection":
        return connectionSummary;
      case "wifi":
        return wifiFacts.ssid;
      // the version once, on About; System says what it holds
      case "about":
        return device.version.split(" ")[0];
      // what this build's System page holds, in its order
      case "system":
        return pageFixedBlocks(page, pageFacts())
          .map((kind) => SYSTEM_BLOCK_NAMES[kind])
          .filter((name): name is Key => name !== undefined)
          .map((name) => t(name))
          .join(", ");
      case "vu": {
        const section = schemaSection("vu");
        const cycle = section?.fields.find((field) => field.key === "vu.cycle");
        return cycle ? subsetSummary(cycle, fieldValue(cycle.key), texts) : "";
      }
      case "standby": {
        const section = schemaSection("standby");
        return section ? standbySummary(section, fieldValue, caps(), texts) : "";
      }
      default: {
        const section = schemaSection(pageSchemaSections(page)[0] ?? "");
        return section ? sectionSummary(section, fieldValue, caps(), texts) : "";
      }
    }
  }

  // the Audio row's summary needs the output list before its page opens
  $effect(() => {
    if (device.audioOutput) refreshAudioOutputs().catch(() => {});
  });

  // the OSD context tri-states repeat the base switches: a
  // heading per context says what they follow. Purely
  // presentational — the schema stays flat.
  function groupOf(field: Field): { name: string; follow: boolean } | null {
    const font = FONT_FIELD.exec(field.key);
    if (font) return { name: fontPartName(font[1]), follow: false };
    if (field.key.startsWith("osd.now-playing.")) {
      return { name: t("settings.groupNowPlaying"), follow: true };
    }
    if (field.key.startsWith("osd.vu.")) {
      return { name: t("settings.groupVu"), follow: true };
    }
    return null;
  }

  // a page's schema sections as loaded sections, in render order;
  // the fields of all of them share one card, a later section
  // opens under its own heading (Startseite's "Colour & style")
  const schemaSections = $derived(
    shownPage
      ? pageSchemaSections(shownPage)
          .map(schemaSection)
          .filter((section): section is Section => section !== null)
      : [],
  );

  // the Now Playing font fields: the schema lists all sizes, then all
  // weights; shown per text part (title: size, weight; artist: …)
  const FONT_FIELD = /^now-playing\.font\.([a-z]+)-(size|weight)$/;
  const FONT_PARTS = ["title", "artist", "album", "quality"];
  function fontPartName(part: string): string {
    switch (part) {
      case "title":
        return t("settings.fontPart.title");
      case "artist":
        return t("settings.fontPart.artist");
      case "album":
        return t("settings.fontPart.album");
      default:
        return t("settings.fontPart.quality");
    }
  }
  function byFontPart(fields: Field[]): Field[] {
    const rank = (field: Field) => {
      const match = FONT_FIELD.exec(field.key);
      return match ? FONT_PARTS.indexOf(match[1]) * 2 + (match[2] === "weight" ? 1 : 0) : -1;
    };
    const fonts = fields.filter((field) => rank(field) >= 0).sort((a, b) => rank(a) - rank(b));
    let next = 0;
    return fields.map((field) => (rank(field) >= 0 ? fonts[next++] : field));
  }

  type Row = { heading: { name: string; follow: boolean } | null; field: Field };

  const rows = $derived.by(() => {
    const out: Row[] = [];
    for (const [index, section] of schemaSections.entries()) {
      // a page's second schema section opens under its heading
      let boundary = index > 0;
      let last: Row["heading"] | undefined;
      for (const field of byFontPart(section.fields)) {
        if (!visibleField(field)) continue;
        const skin = skinOf(field.key);
        if (route.skin ? skin !== route.skin : skin !== null) continue;
        let heading = groupOf(field);
        if (boundary) {
          heading = { name: sectionTitle(section.title, section.id), follow: false };
          boundary = false;
        }
        out.push({
          heading: heading !== null && heading.name !== last?.name ? heading : null,
          field,
        });
        last = heading;
      }
    }
    return out;
  });

  // the rows cut into boxes at each heading
  // a field without a group after a grouped run opens a box of its
  // own again (the controls after the font groups), headless
  type Box = { heading: Row["heading"]; fields: Field[] };
  const boxes = $derived.by(() => {
    const out: Box[] = [];
    let grouped = false;
    let alone = false;
    for (const row of rows) {
      const current = out[out.length - 1];
      const own = groupOf(row.field) !== null;
      // a list control (buttons, quality parts, skins) is big enough
      // to stand in a box of its own, and so is what follows it
      const list =
        row.field.kind.type === "ordered-subset" || row.field.kind.type === "permutation";
      if (row.heading || !current || list || alone || (grouped && !own)) {
        out.push({ heading: row.heading, fields: [row.field] });
      } else current.fields.push(row.field);
      grouped = own || (row.heading !== null && grouped);
      alone = list;
    }
    return out;
  });

  const fixedBlocks = $derived(shownPage ? pageFixedBlocks(shownPage, pageFacts()) : []);

  function openSkin(skin: string): void {
    if (shownPage) navigate(`/settings/${shownPage.id}/${skin}`);
  }

  // a skin left the cycle while its options were open
  $effect(() => {
    if (route.skin && route.section && rows.length === 0 && settingsStore.loaded) {
      navigate(`/settings/${route.section}`, { replace: true });
    }
  });

  onMount(() => {
    void loadSettings();
    const stopFeed = startSettingsFeed();
    const stopSystemFacts = startSystemFacts();
    return () => {
      stopFeed();
      stopSystemFacts();
    };
  });

  // the browser-language override's dropdown (the ChoiceControl
  // select look): more locales will come, a segmented row would
  // not fit them
  let langOpen = $state(false);
  const langOptions = $derived([
    { value: "follow", label: t("general.likePlayer") },
    { value: "de", label: "Deutsch" },
    { value: "en", label: "English" },
  ] satisfies { value: "follow" | "de" | "en"; label: string }[]);
  const overrideValue = $derived(browserOverride() ?? "follow");
  const overrideLabel = $derived(
    langOptions.find((option) => option.value === overrideValue)?.label ?? "",
  );

  function pickLanguage(value: "follow" | "de" | "en") {
    langOpen = false;
    setBrowserOverride(value === "follow" ? null : value);
  }

  // two-pane: the selected row stays in view inside the list's own
  // scroll, e.g. after a deep link to a page further down
  let listEl = $state<HTMLElement | null>(null);
  $effect(() => {
    const id = shownPage?.id;
    if (!twoPane || !listEl || !id) return;
    const row = listEl.querySelector<HTMLElement>(".row.active");
    row?.scrollIntoView({ block: "nearest" });
  });

  function groupHeading(id: SettingsGroup["id"]): string {
    return t(`settings.group.${id}`);
  }
</script>

{#snippet pageRow(page: SettingsPage)}
  <Link class="row{page.id === shownPage?.id ? ' active' : ''}" href={`/settings/${page.id}`}>
    <span class="icon"><Icon name={page.icon} size={22} /></span>
    <span class="meta">
      <span class="name">{sectionTitleOf(page.id)}</span>
      {#if pageSummary(page)}
        <span class="summary">{pageSummary(page)}</span>
      {/if}
    </span>
    <span class="chev"><Icon name="chevronRight" size={18} /></span>
  </Link>
{/snippet}

{#snippet fixedBody(kind: FixedBlock)}
  {#if kind === "audio"}
    <Audio />
  {:else if kind === "connection"}
    <Connection />
  {:else if kind === "wifi"}
    <Wifi />
  {:else if kind === "update"}
    <Update />
  {:else if kind === "backup"}
    <Backup />
  {:else if kind === "restart"}
    <Restart />
  {:else if kind === "about"}
    <About />
  {:else if kind === "diagnostics"}
    <Diagnostics />
  {:else if kind === "ssh"}
    <Ssh />
  {:else if kind === "timezone"}
    {#if device.timezone}
      <section class="card time">
        <h2 class="titled"><Icon name="globe" size={18} /> {t("settings.timeSection")}</h2>
        <TimezonePicker />
      </section>
    {/if}
  {/if}
{/snippet}

<!-- the per-browser language override: a settings row like the
     schema's own (label + help left, the dropdown right), so it
     sits in the General box next to the device language -->
{#snippet browserLanguageRow()}
  <div class="field lang-row">
    <div class="texts">
      <span class="label">{t("general.browserLanguage")}</span>
      <span class="help">{t("general.browserLanguageHint")}</span>
    </div>
    <button class="select" onclick={() => (langOpen = true)}>
      <span class="value">{overrideLabel}</span>
      <Icon name="chevronDown" size={18} />
    </button>
  </div>
  <Sheet bind:open={langOpen} title={t("general.browserLanguage")}>
    <div class="options">
      {#each langOptions as option (option.value)}
        <button
          class={["option", { active: option.value === overrideValue }]}
          onclick={() => pickLanguage(option.value)}
        >
          {option.label}
          {#if option.value === overrideValue}
            <Icon name="check" size={20} />
          {/if}
        </button>
      {/each}
    </div>
  </Sheet>
{/snippet}

{#snippet pageBody(withTitle: boolean)}
  {#if withTitle}
    {#if route.skin}
      <button
        class="pane-back"
        onclick={() => navigate(route.section ? `/settings/${route.section}` : "/settings")}
      >
        <Icon name="chevronLeft" size={18} />
        {sectionTitleOf(shownPage?.id ?? null)}
      </button>
      <h2 class="pane-title">{skinLabel(route.skin)}</h2>
    {:else}
      <h2 class="pane-title">
        {#if shownPage}<Icon name={shownPage.icon} size={22} />{/if}
        {sectionTitleOf(shownPage?.id ?? null)}
      </h2>
    {/if}
  {/if}
  <!-- every heading opens its own box: the fields before the first
       heading share one, each group (Titel, Interpret, …) gets one -->
  {#each boxes as box, index (index)}
    <div class="box">
      {#if box.heading}
        <div class="group">
          <span class="group-name">{box.heading.name}</span>
          {#if box.heading.follow}
            <span class="group-help">{t("settings.groupFollows")}</span>
          {/if}
        </div>
      {/if}
      <div class="fields">
        {#each box.fields as field (field.key)}
          <FieldRow {field} onopenskin={openSkin} />
          {#if field.key === "ui.language" && fixedBlocks.includes("browser-language")}
            {@render browserLanguageRow()}
          {/if}
        {/each}
      </div>
    </div>
  {/each}
  {#each fixedBlocks as kind (kind)}
    {@render fixedBody(kind)}
  {/each}
{/snippet}

<main class="settings" class:twopane={twoPane}>
  {#if !settingsStore.loaded}
    {#if settingsStore.error}
      <p class="state">{t("settings.loadFailed")}</p>
      <button class="ghost" onclick={() => void loadSettings()}>
        {t("settings.retry")}
      </button>
    {:else}
      <p class="state">{t("app.loading")}</p>
    {/if}
  {:else if !twoPane && shownPage}
    <!-- phone: the page detail, the top bar holds its title -->
    <section class="detail" use:scrollable={"settings-fields"}>
      {@render pageBody(false)}
    </section>
  {:else}
    <nav
      class="list"
      aria-label={t("settings.title")}
      use:scrollable={"settings-list"}
      bind:this={listEl}
    >
      {#each groups as group (group.id)}
        <div class="group-block">
          <h2 class="group-heading">{groupHeading(group.id)}</h2>
          {#each group.pages as page (page.id)}
            {@render pageRow(page)}
          {/each}
        </div>
      {/each}
    </nav>
    {#if twoPane}
      {#if shownPage}
        <section class="detail" use:scrollable={"settings-fields"}>
          {@render pageBody(true)}
        </section>
      {:else}
        <p class="state">{t("settings.chooseSection")}</p>
      {/if}
    {/if}
  {/if}
</main>

{#if settingsStore.toast}
  <div class="toast" role="status">{settingsStore.toast}</div>
{/if}

<style>
  .settings {
    width: 100%;
    max-width: 560px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-2) max(24px, var(--safe-l)) calc(var(--sp-7) + var(--safe-b));
  }
  .state {
    padding: var(--sp-4) 0;
    font-size: 15px;
    color: var(--dim);
    text-align: center;
  }

  /* ── the grouped page list ── */
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .group-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .group-heading {
    padding: 0 var(--sp-4);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--mute);
  }
  /* the row markup lives in the Link component, so its styles
     reach through the component boundary */
  .list :global(.row) {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 64px;
    padding: var(--sp-2) var(--sp-4);
    border: 1px solid var(--hairline);
    border-radius: var(--r-14);
    background: var(--glass);
    text-align: left;
    transition:
      transform var(--t-press) var(--ease),
      background var(--t-press) var(--ease);
  }
  .list :global(.row:active) {
    transform: scale(0.98);
  }
  .icon {
    flex: 0 0 auto;
    width: 28px;
    display: flex;
    justify-content: center;
    color: var(--accent-live);
  }
  .chev {
    flex: 0 0 auto;
    color: var(--mute);
  }
  .meta {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
  }
  .summary {
    font-size: 13px;
    color: var(--mute);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list :global(.row.active) {
    background: color-mix(in srgb, var(--accent-live) 10%, transparent);
    border-color: color-mix(in srgb, var(--accent-live) 40%, transparent);
  }

  /* ── a page detail: the fields card over the fixed cards ── */
  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .fields {
    background: var(--glass);
    border: 1px solid var(--hairline);
    border-radius: var(--r-14);
    padding: var(--sp-2) var(--sp-4);
  }
  .pane-title {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: 16px;
    font-weight: 650;
    padding: var(--sp-2) 0 var(--sp-3);
  }
  .pane-title :global(svg) {
    flex: none;
  }
  .fields > :global(.field + .field),
  .fields > :global(.field + .lang-row),
  .fields > :global(.lang-row + .field) {
    border-top: 1px solid var(--hairline);
  }
  .pane-back {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 36px;
    padding: 0 var(--sp-2) 0 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--accent-live);
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  /* a box's heading sits above it, like the list's group headings */
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2) var(--sp-4) 0;
  }
  .group-name {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--mute);
  }
  .group-help {
    font-size: 12px;
    color: var(--mute);
  }
  /* the timezone card: the picker's row opens straight under the
     card's heading, no rule above it */
  .time :global(.changerow) {
    margin-top: 0;
    padding-top: 0;
    border-top: 0;
  }

  /* the per-browser language row: FieldRow's grammar (it lives in
     the same box as the schema rows, the rule between them comes
     from .fields) */
  .lang-row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
  }
  .lang-row .texts {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .lang-row .label {
    font-size: 15px;
    color: var(--text);
  }
  .lang-row .help {
    font-size: 12px;
    color: var(--mute);
  }
  .select {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 36px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .select .value {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .select :global(svg) {
    color: var(--mute);
  }
  .options {
    display: flex;
    flex-direction: column;
  }
  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 48px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-8);
    font-size: 15px;
    color: var(--text);
  }
  .option.active {
    color: var(--accent-live);
    font-weight: 650;
  }
  .option:active {
    background: var(--pill);
  }

  /* ── wide landscape: the grouped list left, the page right ── */
  .twopane {
    max-width: 960px;
    display: grid;
    grid-template-columns: minmax(280px, 380px) minmax(0, 560px);
    gap: var(--sp-5);
    align-items: start;
    justify-content: center;
  }
  /* the page list scrolls on its own, pinned under the top bar,
     so the detail can be long without dragging the list away */
  .twopane .list {
    position: sticky;
    top: calc(var(--bar-total) + var(--sp-2));
    max-height: calc(100dvh - var(--bar-total) - var(--sp-2) - var(--sp-7));
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-bottom: var(--sp-4);
    /* room between the rows and the list's own scrollbar */
    padding-right: var(--sp-3);
    scrollbar-gutter: stable;
    scrollbar-width: thin;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: calc(var(--sp-4) + var(--safe-b));
    transform: translateX(-50%);
    max-width: min(90vw, 480px);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-14);
    background: var(--panel);
    border: 1px solid var(--hairline);
    font-size: 14px;
    color: var(--danger);
    z-index: 50;
  }
</style>
