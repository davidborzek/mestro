// the Now Playing font table: rows title/artist/album/quality,
// columns size/weight, each cell a stepper bound by its schema
// field's min/max/step. DOM-free so bun tests the bounds.

import type { Field } from "./protocol";

export const FONT_LINES = ["title", "artist", "album", "quality"] as const;
export type FontLine = (typeof FONT_LINES)[number];

export type FontCell = {
  key: string;
  min: number;
  max: number;
  step: number;
  unit?: string;
};

export type FontRow = { line: FontLine; size: FontCell; weight: FontCell };

function cellOf(fields: Field[], key: string): FontCell | null {
  const field = fields.find((candidate) => candidate.key === key);
  if (!field || field.kind.type !== "number") return null;
  const { min, max, step, unit } = field.kind;
  return { key, min, max, step, unit };
}

// the table needs all eight number fields; a schema missing any
// of them falls back to plain rows (null)
export function fontTable(fields: Field[]): FontRow[] | null {
  const rows: FontRow[] = [];
  for (const line of FONT_LINES) {
    const size = cellOf(fields, `now-playing.font.${line}-size`);
    const weight = cellOf(fields, `now-playing.font.${line}-weight`);
    if (!size || !weight) return null;
    rows.push({ line, size, weight });
  }
  return rows;
}

// one stepper press: a step up or down, held inside min..max
export function stepFont(cell: FontCell, current: unknown, direction: 1 | -1): number {
  const base = typeof current === "number" ? current : cell.min;
  const next = Math.min(cell.max, Math.max(cell.min, base + direction * cell.step));
  // 0.1 steps must not drift (28.000000000000004)
  return Math.round(next * 1e6) / 1e6;
}

export function canStepFont(cell: FontCell, current: unknown, direction: 1 | -1): boolean {
  return stepFont(cell, current, direction) !== (typeof current === "number" ? current : NaN);
}

// the group's reset: every font key the settings overlay wrote
export function fontResetKeys(rows: FontRow[], isOverridden: (key: string) => boolean): string[] {
  return rows.flatMap((row) => [row.size.key, row.weight.key]).filter(isOverridden);
}
