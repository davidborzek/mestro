// the settings' structure: four groups, each with its pages. A
// page is a route section — schema sections rendered as field
// rows, a fixed hand-built component, or both. Pure data plus
// the visibility rules, DOM-free so bun test covers it.

import type { IconName } from "../components/Icon.svelte";

export type SettingsGroupId = "sound" | "screen" | "connection" | "device";

export const SETTINGS_GROUP_IDS: SettingsGroupId[] = ["sound", "screen", "connection", "device"];

// the hello capabilities a page can require
export interface PageFacts {
  audioOutput: boolean;
  wifi: boolean;
  ota: boolean;
  backup: boolean;
  ssh: boolean;
}

// a fixed block's component kind
export type FixedBlock =
  | "audio"
  | "connection"
  | "wifi"
  | "update"
  | "backup"
  | "restart"
  | "about"
  | "diagnostics"
  | "ssh"
  // the timezone card on the General page (capability-gated there)
  | "timezone"
  // the per-browser language override on the General page — a web
  // client's own row, no device setting behind it; it renders inside
  // the schema box, right after the device language
  | "browser-language";

// a fixed block may need a capability of its own (Update needs
// `ota`): on a merged page the block drops out, the page stays
export type PageBlock =
  { kind: "schema"; section: string } | { kind: "fixed"; fixed: FixedBlock; cap?: keyof PageFacts };

export interface SettingsPage {
  // the route's section id
  id: string;
  group: SettingsGroupId;
  icon: IconName;
  blocks: PageBlock[];
  caps: (keyof PageFacts)[];
}

const page = (
  id: string,
  group: SettingsGroupId,
  icon: IconName,
  blocks: PageBlock[],
  caps: (keyof PageFacts)[] = [],
): SettingsPage => ({ id, group, icon, blocks, caps });

const schema = (section: string): PageBlock => ({ kind: "schema", section });
const fixed = (block: FixedBlock, cap?: keyof PageFacts): PageBlock => ({
  kind: "fixed",
  fixed: block,
  cap,
});

export const SETTINGS_PAGES: SettingsPage[] = [
  // Sound
  page("audio", "sound", "speaker", [fixed("audio")], ["audioOutput"]),
  // Screen
  page("now-playing", "screen", "music", [schema("now-playing")]),
  page("vu", "screen", "vu", [schema("vu")]),
  page("standby", "screen", "moon", [schema("standby")]),
  page("display", "screen", "sun", [schema("display")]),
  page("home", "screen", "home", [schema("home")]),
  page("theme", "screen", "palette", [schema("theme")]),
  page("notifications", "screen", "bell", [schema("notifications")]),
  // Connection
  page("connection", "connection", "ma", [fixed("connection")]),
  page("wifi", "connection", "wifi", [fixed("wifi")], ["wifi"]),
  // Device: General first (language, keyboard and this browser's
  // own language, plus the player's time zone), System gathers the
  // things you do to the player (update, backup, SSH, restart and
  // reset), About what it is and its diagnostics
  page("general", "device", "globe", [
    schema("general"),
    fixed("browser-language"),
    fixed("timezone"),
  ]),
  page("system", "device", "restart", [
    fixed("update", "ota"),
    fixed("backup", "backup"),
    fixed("ssh", "ssh"),
    fixed("restart"),
  ]),
  page("about", "device", "info", [fixed("about"), fixed("diagnostics")]),
];

export interface SettingsGroup {
  id: SettingsGroupId;
  pages: SettingsPage[];
}

function pageAvailable(
  page: SettingsPage,
  facts: PageFacts,
  schemaVisible: (section: string) => boolean,
): boolean {
  return (
    page.caps.every((cap) => facts[cap]) &&
    page.blocks.some((block) =>
      block.kind === "fixed" ? !block.cap || facts[block.cap] : schemaVisible(block.section),
    )
  );
}

// the groups with their pages, in list order: pages this build
// lacks (a capability, an invisible schema section) drop out,
// an empty group hides
export function settingsGroups(
  facts: PageFacts,
  schemaVisible: (section: string) => boolean,
): SettingsGroup[] {
  return SETTINGS_GROUP_IDS.map((id) => ({
    id,
    pages: SETTINGS_PAGES.filter(
      (page) => page.group === id && pageAvailable(page, facts, schemaVisible),
    ),
  })).filter((group) => group.pages.length > 0);
}

// the route's page when this build has it (its capabilities and
// schema); anything else — unknown, or not available here — is
// null and falls back like an unknown section does
export function openPage(
  id: string | null,
  facts: PageFacts,
  schemaVisible: (section: string) => boolean,
): SettingsPage | null {
  if (id === null) return null;
  for (const group of settingsGroups(facts, schemaVisible)) {
    const found = group.pages.find((page) => page.id === id);
    if (found) return found;
  }
  return null;
}

// a page's schema sections, in render order
export function pageSchemaSections(page: SettingsPage): string[] {
  return page.blocks
    .filter((block): block is Extract<PageBlock, { kind: "schema" }> => block.kind === "schema")
    .map((block) => block.section);
}

// a page's fixed blocks this build has, in render order (without
// facts: all of them)
export function pageFixedBlocks(page: SettingsPage, facts?: PageFacts): FixedBlock[] {
  return page.blocks
    .filter((block): block is Extract<PageBlock, { kind: "fixed" }> => block.kind === "fixed")
    .filter((block) => !facts || !block.cap || facts[block.cap])
    .map((block) => block.fixed);
}
