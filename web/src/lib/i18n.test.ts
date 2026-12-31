import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import schema from "./mockSchema.json";

// i18n.svelte.ts uses runes, which bun test cannot run: read its
// string tables as text instead
const source = readFileSync(new URL("./i18n.svelte.ts", import.meta.url), "utf8");

function table(from: string, locale: "de" | "en"): Set<string> {
  const start = source.indexOf(`  ${locale}: {`, source.indexOf(from));
  let depth = 0;
  let end = source.indexOf("{", start);
  for (; end < source.length; end++) {
    if (source[end] === "{") depth++;
    else if (source[end] === "}" && --depth === 0) break;
  }
  const body = source.slice(start, end);
  return new Set([...body.matchAll(/^\s*"([^"]+)":/gm)].map((match) => match[1]));
}

const VU_SKIN_FIELD = /^vu\.[a-z0-9-]+\.(info|glow|meters|gradient)$/;

describe("strings", () => {
  test("the app strings carry the same keys in de and en", () => {
    const de = table("const strings", "de");
    const en = table("const strings", "en");
    expect([...de].filter((key) => !en.has(key))).toEqual([]);
    expect([...en].filter((key) => !de.has(key))).toEqual([]);
  });

  test("every schema label, help line and option has its German text", () => {
    const de = table("const schemaStrings", "de");
    const needed = new Set<string>();
    for (const section of schema.sections) {
      needed.add(`settings.section.${section.id}`);
      for (const field of section.fields as {
        key: string;
        help?: string;
        kind: { options?: { value: string; preview?: string; help?: string }[] };
      }[]) {
        if (!VU_SKIN_FIELD.test(field.key)) needed.add(`settings.${field.key}`);
        if (field.help) needed.add(`settings.${field.key}.help`);
        for (const option of field.kind.options ?? []) {
          // previewed options are skin names: shown as they are
          if (!option.preview) needed.add(`settings.option.${option.value}`);
          if (option.help) needed.add(`settings.${field.key}.${option.value}.help`);
        }
      }
    }
    expect([...needed].filter((key) => !de.has(key))).toEqual([]);
  });
});
