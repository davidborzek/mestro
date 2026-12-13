// the settings overview's structure: which sections exist, in which
// group, in which order. The one place for it — the web owns it
// because the hand-built sections (connection, audio, the device
// pages) are not in the schema the Rust side serves, so only the web
// sees every section. The overview list and the desktop sidebar both
// render from this. DOM-free so bun tests it.

import {
  AUDIO_SECTION_ID,
  BACKUP_SECTION_ID,
  DIAGNOSTICS_SECTION_ID,
  MA_SECTION_ID,
  NETWORK_SECTION_ID,
  RESET_SECTION_ID,
  UPDATE_SECTION_ID,
} from "./settingsSections";

export type OverviewGroupId = "music" | "screen" | "appearance" | "device";

export type OverviewGroup = { id: OverviewGroupId; sectionIds: string[] };

const OVERVIEW_ORDER: { id: OverviewGroupId; sectionIds: string[] }[] = [
  { id: "music", sectionIds: [MA_SECTION_ID, AUDIO_SECTION_ID] },
  { id: "screen", sectionIds: ["now-playing", "vu", "home", "standby", "display"] },
  { id: "appearance", sectionIds: ["theme", "notifications"] },
  {
    id: "device",
    sectionIds: [
      NETWORK_SECTION_ID,
      BACKUP_SECTION_ID,
      UPDATE_SECTION_ID,
      DIAGNOSTICS_SECTION_ID,
      RESET_SECTION_ID,
    ],
  },
];

// the groups for the sections that exist here, in the fixed order;
// a section the web does not know (a newer device) joins the screen
// group's end, empty groups drop out
export function overviewGroups(existing: string[]): OverviewGroup[] {
  const known = new Set(OVERVIEW_ORDER.flatMap((group) => group.sectionIds));
  const unknown = existing.filter((id) => !known.has(id));
  return OVERVIEW_ORDER.map((group) => ({
    id: group.id,
    sectionIds: [
      ...group.sectionIds.filter((id) => existing.includes(id)),
      ...(group.id === "screen" ? unknown : []),
    ],
  })).filter((group) => group.sectionIds.length > 0);
}

// the one highlighted section: the open one, and on a wide screen
// (the sidebar is always there) the first one when none is open
export function activeSectionId(
  groups: OverviewGroup[],
  openId: string | null,
  sidebar: boolean,
): string | null {
  const all = groups.flatMap((group) => group.sectionIds);
  if (openId !== null && all.includes(openId)) return openId;
  return sidebar ? (all[0] ?? null) : null;
}
