// the hand-built settings sections the served schema does not
// carry: the MA connection and the device sections — all render
// fixed pages, not schema fields. DOM-free so bun test covers the
// visibility rules. Where each one sits in the overview is
// settingsOverview.ts' business.

export const MA_SECTION_ID = "connection";
export const AUDIO_SECTION_ID = "audio";
export const NETWORK_SECTION_ID = "network";
export const BACKUP_SECTION_ID = "backup";
export const UPDATE_SECTION_ID = "update";
export const DIAGNOSTICS_SECTION_ID = "diagnostics";
export const RESET_SECTION_ID = "reset";

// the device sections in list order
export const DEVICE_SECTION_IDS = [
  AUDIO_SECTION_ID,
  NETWORK_SECTION_ID,
  BACKUP_SECTION_ID,
  UPDATE_SECTION_ID,
  DIAGNOSTICS_SECTION_ID,
  RESET_SECTION_ID,
] as const;
export type DeviceSectionId = (typeof DEVICE_SECTION_IDS)[number];

// the hello capabilities that decide which device sections exist
export interface DeviceSectionFacts {
  audioOutput: boolean;
  timezone: boolean;
  wifi: boolean;
  backup: boolean;
  ota: boolean;
}

function available(id: DeviceSectionId, facts: DeviceSectionFacts): boolean {
  switch (id) {
    case AUDIO_SECTION_ID:
      return facts.audioOutput;
    case NETWORK_SECTION_ID:
      return facts.timezone || facts.wifi;
    case BACKUP_SECTION_ID:
      return facts.backup;
    case UPDATE_SECTION_ID:
      return facts.ota;
    case DIAGNOSTICS_SECTION_ID:
    case RESET_SECTION_ID:
      return true;
  }
}

export function availableDeviceSections(facts: DeviceSectionFacts): DeviceSectionId[] {
  return DEVICE_SECTION_IDS.filter((id) => available(id, facts));
}

// the route's section when it is a device section this build has;
// anything else (unknown, or unavailable here) is null and falls
// back like an unknown section does
export function openDeviceSection(
  id: string | null,
  facts: DeviceSectionFacts,
): DeviceSectionId | null {
  return availableDeviceSections(facts).find((candidate) => candidate === id) ?? null;
}

// the hello capabilities that decide what the network row can show
export interface NetworkFacts {
  timezone: boolean;
  wifi: boolean;
}

// the network row's status: the wifi network the player is on, else
// the timezone it runs in, else nothing
export function systemSummaryText(
  facts: NetworkFacts,
  wifiSsid: string,
  zoneLabel: string | null,
): string {
  if (facts.wifi && wifiSsid) return wifiSsid;
  if (facts.timezone && zoneLabel) return zoneLabel;
  return "";
}
