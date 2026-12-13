import { describe, expect, test } from "bun:test";
import { cellView, nextCellWrite, osdMatrix, type CellView } from "./osdMatrix";
import goldenJson from "./mockSchema.json";
import type { Schema } from "./protocol";

const golden = goldenJson as Schema;
const popupFields = golden.sections.find((section) => section.id === "notifications")!.fields;

describe("osdMatrix", () => {
  test("maps rows to the base switches and the two override columns", () => {
    const rows = osdMatrix(popupFields);
    expect(rows?.map((row) => row.row)).toEqual(["transport", "track", "queue", "volume"]);
    expect(rows?.[1]).toEqual({
      row: "track",
      everywhere: "osd.track",
      contexts: { "now-playing": "osd.now-playing.track", vu: "osd.vu.track" },
    });
  });

  test("a schema missing a key, or with the wrong kind, has no matrix", () => {
    expect(osdMatrix(popupFields.filter((field) => field.key !== "osd.vu.queue"))).toBeNull();
    expect(osdMatrix(popupFields.filter((field) => field.key !== "osd.volume"))).toBeNull();
    const wrongKind = popupFields.map((field) =>
      field.key === "osd.queue" ? { ...field, kind: { type: "inherit-bool" as const } } : field,
    );
    expect(osdMatrix(wrongKind)).toBeNull();
  });
});

describe("cellView", () => {
  test("an unset override follows the everywhere value", () => {
    expect(cellView(null, true, false)).toEqual({ state: "inherit", shown: true, pinned: false });
    expect(cellView(undefined, false, false)).toEqual({
      state: "inherit",
      shown: false,
      pinned: false,
    });
  });

  test("explicit values show themselves; a config-file pin is flagged", () => {
    expect(cellView(false, true, true)).toEqual({ state: "off", shown: false, pinned: false });
    expect(cellView(true, false, false)).toEqual({ state: "on", shown: true, pinned: true });
  });
});

describe("nextCellWrite", () => {
  const view = (state: CellView["state"], pinned = false): CellView => ({
    state,
    shown: state === "on",
    pinned,
  });

  test("cycles inherit → on → off → inherit, the order of the Inherit/On/Off control", () => {
    expect(nextCellWrite(view("inherit"))).toEqual({ action: "set", value: true });
    expect(nextCellWrite(view("on"))).toEqual({ action: "set", value: false });
    expect(nextCellWrite(view("off"))).toEqual({ action: "reset" });
  });

  test("three taps from inherit come back to inherit", () => {
    let current = view("inherit");
    for (let tap = 0; tap < 3; tap += 1) {
      const write = nextCellWrite(current);
      current = write.action === "reset" ? view("inherit") : view(write.value ? "on" : "off");
    }
    expect(current.state).toBe("inherit");
  });

  test("a pinned cell skips inherit, it cannot be reached", () => {
    expect(nextCellWrite(view("off", true))).toEqual({ action: "set", value: true });
    expect(nextCellWrite(view("on", true))).toEqual({ action: "set", value: false });
  });
});
