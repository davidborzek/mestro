// the overview icon of each settings section, by section id (the
// schema's Material Symbols names are not used: the hand-built
// sections have none, and one table keeps the set consistent)

import type { IconName } from "../components/Icon.svelte";

const SECTION_ICONS: Record<string, IconName> = {
  connection: "ma",
  audio: "speaker",
  "now-playing": "nowPlaying",
  vu: "vu",
  home: "home",
  standby: "clock",
  display: "sun",
  theme: "palette",
  notifications: "bubble",
  network: "wifi",
  backup: "download",
  update: "restart",
  diagnostics: "bug",
  reset: "power",
};

export const sectionIcon = (id: string): IconName => SECTION_ICONS[id] ?? "settings";
