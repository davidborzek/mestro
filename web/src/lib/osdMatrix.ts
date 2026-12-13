// the pop-up matrix: rows transport/track/queue/volume, columns
// everywhere / Now Playing / VU. "Everywhere" is the base switch
// (osd.<row>, a bool); the other two columns are the inherit-bool
// overrides (osd.now-playing.<row>, osd.vu.<row>). DOM-free so bun
// tests the mapping and the tap cycle.

import type { Field } from "./protocol";
import { basePinned, triStateValue } from "./settingsSchema";

export const OSD_ROWS = ["transport", "track", "queue", "volume"] as const;
export type OsdRow = (typeof OSD_ROWS)[number];

export const OSD_CONTEXTS = ["now-playing", "vu"] as const;
export type OsdContext = (typeof OSD_CONTEXTS)[number];

export type MatrixRow = {
  row: OsdRow;
  // the base switch
  everywhere: string;
  // the per-context overrides
  contexts: Record<OsdContext, string>;
};

// the matrix needs the four base bools and all eight overrides; a
// schema missing any falls back to plain rows (null)
export function osdMatrix(fields: Field[]): MatrixRow[] | null {
  const kindOf = (key: string) => fields.find((field) => field.key === key)?.kind.type;
  const rows: MatrixRow[] = [];
  for (const row of OSD_ROWS) {
    const everywhere = `osd.${row}`;
    const contexts = {
      "now-playing": `osd.now-playing.${row}`,
      vu: `osd.vu.${row}`,
    };
    if (kindOf(everywhere) !== "bool") return null;
    if (OSD_CONTEXTS.some((context) => kindOf(contexts[context]) !== "inherit-bool")) return null;
    rows.push({ row, everywhere, contexts });
  }
  return rows;
}

// what an override cell shows. `shown` is the effective value:
// an explicit On/Off, else the "everywhere" value it follows
export type CellView = {
  state: "on" | "off" | "inherit";
  shown: boolean;
  // the config file pins the key: a reset cannot reach inherit
  pinned: boolean;
};

export function cellView(value: unknown, everywhere: boolean, overridden: boolean): CellView {
  const state = triStateValue(value);
  return {
    state,
    shown: state === "inherit" ? everywhere : state === "on",
    pinned: basePinned(value, overridden),
  };
}

export type CellWrite = { action: "set"; value: boolean } | { action: "reset" };

// One tap on an override cell: inherit → on → off → inherit, the
// order of the Inherit/On/Off control the cells replace. A key the
// config file pins cannot return to inherit (the reset changes
// nothing), so a pinned cell that is off goes to on instead and the
// cycle runs between the two explicit values.
export function nextCellWrite(view: CellView): CellWrite {
  if (view.state === "inherit") return { action: "set", value: true };
  if (view.state === "on") return { action: "set", value: false };
  return view.pinned ? { action: "set", value: true } : { action: "reset" };
}
