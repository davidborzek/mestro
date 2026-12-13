// the dim status line under each overview row ("Amber · Tonal",
// "Unten · 2 s", …): one small function per section, computed from
// the current settings values and the device facts. DOM-free so bun
// tests every line; the store wires the real readers in.

import {
  AUDIO_SECTION_ID,
  BACKUP_SECTION_ID,
  DIAGNOSTICS_SECTION_ID,
  MA_SECTION_ID,
  NETWORK_SECTION_ID,
  RESET_SECTION_ID,
  UPDATE_SECTION_ID,
} from "./settingsSections";

export type StatusContext = {
  // a setting's effective value (undefined/null = unset)
  value: (key: string) => unknown;
  // the localized label of the option a choice setting holds
  choice: (key: string) => string;
  // a skin's display name
  skin: (skin: string) => string;
  t: (key: StatusKey, vars?: Record<string, string>) => string;
  // formats a decimal in the UI language (1.5 → "1,5")
  decimal: (value: number) => string;
  // facts the schema does not carry
  maSummary: string;
  audioOutput: string;
  networkSummary: string;
  version: string;
};

export type StatusKey =
  | "status.inlineVu"
  | "status.vuSkins"
  | "status.vuFirst"
  | "status.standby"
  | "status.seconds"
  | "status.backup"
  | "status.diagnostics";

const join = (parts: string[]) => parts.filter((part) => part !== "").join(" · ");

function nowPlaying(c: StatusContext): string {
  const meter = String(c.value("now-playing.inline-vu") ?? "");
  return join([
    c.choice("now-playing.layout"),
    meter && meter !== "off"
      ? c.t("status.inlineVu", { kind: c.choice("now-playing.inline-vu") })
      : "",
  ]);
}

function vu(c: StatusContext): string {
  const cycle = c.value("vu.cycle");
  const skins = Array.isArray(cycle) ? (cycle as string[]) : [];
  if (skins.length === 0) return "";
  return join([
    c.t("status.vuSkins", { count: String(skins.length) }),
    c.t("status.vuFirst", { skin: c.skin(skins[0]) }),
  ]);
}

function display(c: StatusContext): string {
  const brightness = c.value("display.brightness");
  const standby = c.value("display.standby-brightness");
  return join([
    typeof brightness === "number" ? `${brightness} %` : "",
    typeof standby === "number" ? c.t("status.standby", { value: String(standby) }) : "",
  ]);
}

function notifications(c: StatusContext): string {
  const duration = c.value("osd.toast-duration");
  return join([
    c.choice("osd.position"),
    typeof duration === "number"
      ? c.t("status.seconds", { value: c.decimal(duration / 1000) })
      : "",
  ]);
}

function standby(c: StatusContext): string {
  return join([c.choice("clock.style"), c.choice("clock.background.source")]);
}

const LINES: Record<string, (c: StatusContext) => string> = {
  [MA_SECTION_ID]: (c) => c.maSummary,
  [AUDIO_SECTION_ID]: (c) => c.audioOutput,
  "now-playing": nowPlaying,
  vu,
  home: (c) => c.choice("hub.layout"),
  standby,
  display,
  theme: (c) => join([c.choice("theme.palette"), c.choice("theme.variant")]),
  notifications,
  [NETWORK_SECTION_ID]: (c) => c.networkSummary,
  [BACKUP_SECTION_ID]: (c) => c.t("status.backup"),
  [UPDATE_SECTION_ID]: (c) => c.version,
  [DIAGNOSTICS_SECTION_ID]: (c) => c.t("status.diagnostics"),
  [RESET_SECTION_ID]: () => "",
};

// a section without a line (an unknown one from a newer device) has none
export function statusLine(sectionId: string, context: StatusContext): string {
  return LINES[sectionId]?.(context) ?? "";
}
