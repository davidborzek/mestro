import { describe, expect, test } from "bun:test";
import type { Field } from "./protocol";
import { canStepFont, fontResetKeys, fontTable, stepFont, type FontCell } from "./fontTable";
import goldenJson from "./mockSchema.json";
import type { Schema } from "./protocol";

const golden = goldenJson as Schema;
const nowPlayingFields = golden.sections.find((section) => section.id === "now-playing")!.fields;

const size: FontCell = { key: "now-playing.font.title-size", min: 8, max: 48, step: 2, unit: "px" };
const weight: FontCell = { key: "now-playing.font.title-weight", min: 100, max: 900, step: 100 };

describe("fontTable", () => {
  test("maps the schema's eight font fields to four rows with their bounds", () => {
    const rows = fontTable(nowPlayingFields);
    expect(rows?.map((row) => row.line)).toEqual(["title", "artist", "album", "quality"]);
    expect(rows?.[0].size).toEqual(size);
    expect(rows?.[3].weight).toEqual({ ...weight, key: "now-playing.font.quality-weight" });
  });

  test("a schema without every font field has no table", () => {
    const missing = nowPlayingFields.filter((field) => field.key !== "now-playing.font.album-size");
    expect(fontTable(missing)).toBeNull();
    const wrongKind: Field[] = nowPlayingFields.map((field) =>
      field.key === "now-playing.font.title-size" ? { ...field, kind: { type: "bool" } } : field,
    );
    expect(fontTable(wrongKind)).toBeNull();
  });
});

describe("stepFont", () => {
  test("steps by the schema's step", () => {
    expect(stepFont(size, 28, 1)).toBe(30);
    expect(stepFont(size, 28, -1)).toBe(26);
    expect(stepFont(weight, 400, 1)).toBe(500);
  });

  test("stops at min and max", () => {
    expect(stepFont(size, 48, 1)).toBe(48);
    expect(stepFont(size, 8, -1)).toBe(8);
    expect(stepFont(weight, 900, 1)).toBe(900);
    expect(stepFont(weight, 100, -1)).toBe(100);
    // a value one step short of the bound lands on it, not past it
    expect(stepFont({ ...size, step: 5 }, 46, 1)).toBe(48);
  });

  test("a missing value starts from min; fractional steps do not drift", () => {
    expect(stepFont(size, null, 1)).toBe(10);
    expect(stepFont({ ...size, step: 0.1 }, 0.2 + 28, 1)).toBe(28.3);
  });

  test("canStepFont is false exactly at the bounds", () => {
    expect(canStepFont(size, 48, 1)).toBe(false);
    expect(canStepFont(size, 48, -1)).toBe(true);
    expect(canStepFont(size, 8, -1)).toBe(false);
    expect(canStepFont(size, 28, 1)).toBe(true);
  });
});

describe("fontResetKeys", () => {
  test("lists only the overridden font keys", () => {
    const rows = fontTable(nowPlayingFields)!;
    const overridden = new Set(["now-playing.font.title-size", "now-playing.font.album-weight"]);
    expect(fontResetKeys(rows, (key) => overridden.has(key))).toEqual([
      "now-playing.font.title-size",
      "now-playing.font.album-weight",
    ]);
    expect(fontResetKeys(rows, () => false)).toEqual([]);
  });
});
