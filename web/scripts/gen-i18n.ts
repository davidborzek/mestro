// regenerates web/src/lib/strings.generated.ts from the one shared
// catalogue (i18n/de.po at the repository root): the entries under
// the web:<key> context become the app's string tables — English is
// the msgid, German the msgstr. Run via `bun run gen:i18n`; the
// committed output is pinned by a freshness test, so a stale file
// fails `bun test` instead of shipping quietly.

import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { parsePo, type PoEntry } from "./parse-po";

const CATALOGUE = join(import.meta.dir, "../../i18n/de.po");
const OUTPUT = join(import.meta.dir, "../src/lib/strings.generated.ts");

// the schema's own key namespace: section titles, field labels and
// help lines, option labels — plus the four shared per-skin VU
// labels (the cycle picks the skins, so their fields are dynamic).
// Everything else under web: is an app string.
const schemaKey = (key: string): boolean =>
  /^settings\.(section|option)\./.test(key) ||
  /^settings\.(now-playing|theme|ui|background|clock|hub|osd|vu|audio|display|general)\./.test(key);

type Pair = { key: string; en: string; de: string };

const split = (entries: PoEntry[]): { app: Pair[]; schema: Pair[] } => {
  const app: Pair[] = [];
  const schema: Pair[] = [];
  for (const entry of entries) {
    if (!entry.ctx.startsWith("web:")) continue;
    const key = entry.ctx.slice("web:".length);
    const pair = { key, en: entry.msgid, de: entry.msgstr };
    (schemaKey(key) ? schema : app).push(pair);
  }
  return { app, schema };
};

const literal = (text: string): string => JSON.stringify(text);

// one table pair: en from the msgids, de from the msgstrs
const table = (name: string, pairs: Pair[]): string[] => {
  const rows = (locale: "en" | "de"): string =>
    pairs
      .map((pair) => `    ${literal(pair.key)}: ${literal(pair[locale])},`)
      .sort()
      .join("\n");
  return [
    `export const ${name} = {`,
    `  en: {`,
    rows("en"),
    `  },`,
    `  de: {`,
    rows("de"),
    `  },`,
    `} as const;`,
  ];
};

export function generate(source: string): string {
  const { app, schema } = split(parsePo(source));
  const head = [
    "// GENERATED from i18n/de.po — regenerate with `bun run gen:i18n`,",
    "// never edit by hand. The app's own strings (t) and the schema-label",
    "// overrides (tf): English is the .po msgid, German its msgstr.",
    "",
  ];
  return (
    head.join("\n") +
    table("appStrings", app).join("\n") +
    "\n\n" +
    table("schemaStrings", schema).join("\n") +
    "\n"
  );
}

if (import.meta.main) {
  const source = await readFile(CATALOGUE, "utf8");
  await writeFile(OUTPUT, generate(source));
  console.log(`wrote ${OUTPUT}`);
}
