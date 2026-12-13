<script lang="ts">
  import { onMount } from "svelte";
  import { layout } from "../../lib/layout.svelte";
  import {
    caps,
    fieldValue,
    deviceSectionFacts,
    loadSettings,
    sectionTitleOf,
    settingsStore,
    skinLabel,
    startSettingsFeed,
  } from "../../lib/settings.svelte";
  import { audioOutputs, refreshAudioOutputs } from "../../lib/audioOutputs.svelte";
  import {
    AUDIO_SECTION_ID,
    availableDeviceSections,
    BACKUP_SECTION_ID,
    DIAGNOSTICS_SECTION_ID,
    MA_SECTION_ID,
    NETWORK_SECTION_ID,
    openDeviceSection,
    RESET_SECTION_ID,
    UPDATE_SECTION_ID,
    type DeviceSectionId,
  } from "../../lib/settingsSections";
  import { activeSectionId, overviewGroups } from "../../lib/settingsOverview";
  import { startSystemFacts } from "../../lib/systemFacts.svelte";
  import { sectionVisible } from "../../lib/settingsSchema";
  import { device } from "../../lib/connection.svelte";
  import { navigate, route, scrollable } from "../../lib/router.svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import Audio from "./Audio.svelte";
  import BackupPage from "./Backup.svelte";
  import Connection from "./Connection.svelte";
  import DiagnosticsPage from "./DiagnosticsPage.svelte";
  import NetworkPage from "./NetworkPage.svelte";
  import OverviewList from "./OverviewList.svelte";
  import ResetPage from "./ResetPage.svelte";
  import SchemaSection from "./SchemaSection.svelte";
  import SettingsFooter from "./SettingsFooter.svelte";
  import SidebarNav from "./SidebarNav.svelte";
  import Update from "../update/Update.svelte";

  // the device settings: a grouped overview (icon, name, status line
  // per section) and one page per section. Phones push the page, the
  // wide landscape layout keeps a sidebar next to it. The open
  // section (and a VU skin's options) live in the URL.

  const twoPane = $derived(layout.shape === "D");

  // the schema's sections that show here; the Audio section is the
  // hand-built device page's (it reads its fields from the schema
  // itself)
  const schemaSections = $derived(
    (settingsStore.schema?.sections ?? []).filter(
      (section) => section.id !== AUDIO_SECTION_ID && sectionVisible(section, fieldValue, caps()),
    ),
  );
  const deviceSection = $derived(openDeviceSection(route.section, deviceSectionFacts()));
  const schemaSection = $derived(
    schemaSections.find((section) => section.id === route.section) ?? null,
  );
  const isConnection = $derived(route.section === MA_SECTION_ID);

  // every section that exists here, in the overview's order
  const groups = $derived(
    overviewGroups([
      MA_SECTION_ID,
      ...schemaSections.map((section) => section.id),
      ...availableDeviceSections(deviceSectionFacts()),
    ]),
  );
  const openId = $derived(
    isConnection ? MA_SECTION_ID : (deviceSection ?? schemaSection?.id ?? null),
  );
  // the wide layout never shows an empty pane: without an open
  // section the first one is selected
  const activeId = $derived(activeSectionId(groups, openId, twoPane));
  const pageId = $derived(twoPane ? activeId : openId);
  const pageDevice = $derived(openDeviceSection(pageId, deviceSectionFacts()));
  const pageSchema = $derived(schemaSections.find((section) => section.id === pageId) ?? null);

  // the Audio row's status needs the output list before its page opens
  $effect(() => {
    if (device.audioOutput) refreshAudioOutputs().catch(() => {});
  });

  function openSkin(skin: string): void {
    if (pageId) navigate(`/settings/${pageId}/${skin}`);
  }

  // a skin left the cycle while its options were open
  $effect(() => {
    if (route.skin && route.section && schemaSection === null && settingsStore.loaded) {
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

  const pageTitle = $derived(route.skin ? skinLabel(route.skin) : sectionTitleOf(pageId));
</script>

{#snippet deviceBody(id: DeviceSectionId)}
  {#if id === AUDIO_SECTION_ID}
    <Audio />
  {:else if id === NETWORK_SECTION_ID}
    <NetworkPage />
  {:else if id === BACKUP_SECTION_ID}
    <BackupPage />
  {:else if id === UPDATE_SECTION_ID}
    <Update />
  {:else if id === DIAGNOSTICS_SECTION_ID}
    <DiagnosticsPage />
  {:else if id === RESET_SECTION_ID}
    <ResetPage />
  {/if}
{/snippet}

{#snippet page()}
  {#if twoPane}
    {#if route.skin && pageId}
      <button class="back-link text" onclick={() => navigate(`/settings/${pageId}`)}>
        <Icon name="chevronLeft" size={18} />
        {sectionTitleOf(pageId)}
      </button>
    {/if}
    <h1>{pageTitle}</h1>
  {/if}
  {#if pageId === MA_SECTION_ID}
    <Connection />
  {:else if pageDevice}
    {@render deviceBody(pageDevice)}
  {:else if pageSchema}
    <SchemaSection section={pageSchema} skin={route.skin} onopenskin={openSkin} />
  {/if}
{/snippet}

<main class="settings" class:twopane={twoPane}>
  {#if !settingsStore.loaded}
    <div class="state">
      {#if settingsStore.error}
        <p>{t("settings.loadFailed")}</p>
        <button class="secondary" onclick={() => void loadSettings()}>
          {t("settings.retry")}
        </button>
      {:else}
        <p>{t("app.loading")}</p>
      {/if}
    </div>
  {:else if twoPane}
    <SidebarNav {groups} {activeId} />
    <section class="content" use:scrollable={"settings-fields"}>
      {@render page()}
    </section>
  {:else if pageId}
    <!-- phone: the section page, the top bar holds its title -->
    <section class="content" use:scrollable={"settings-fields"}>
      {@render page()}
    </section>
  {:else}
    <section class="content" use:scrollable={"settings-list"}>
      <h1>{t("settings.title")}</h1>
      <OverviewList {groups} />
      <SettingsFooter />
    </section>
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
    padding: var(--sp-1) max(16px, var(--safe-l)) calc(var(--sp-8) + var(--safe-b));
  }
  .content {
    display: flex;
    flex-direction: column;
    gap: 28px;
    min-width: 0;
  }
  h1 {
    font: var(--t-title);
    padding: var(--sp-2) var(--sp-1) 0;
  }
  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-4) 0;
    font: var(--t-body);
    color: var(--dim);
    text-align: center;
  }
  .back-link {
    align-self: flex-start;
    margin-left: calc(-1 * var(--sp-2));
  }

  /* ── wide landscape: the sidebar left, the page right ── */
  .twopane {
    max-width: 1080px;
    display: grid;
    grid-template-columns: 280px minmax(0, 1fr);
    gap: 0;
    align-items: start;
    padding: 0;
  }
  .twopane .content {
    max-width: 720px;
    padding: var(--sp-2) 40px calc(var(--sp-8) + var(--safe-b));
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: calc(var(--sp-4) + var(--safe-b));
    transform: translateX(-50%);
    max-width: min(90vw, 480px);
    padding: var(--sp-3) var(--sp-4);
    border-radius: var(--r-14);
    background: var(--surface-2);
    border: 1px solid var(--hairline);
    font: var(--t-small);
    color: var(--danger);
    z-index: 50;
  }
</style>
