// the catalogue's guarantees, checked against the real files: the
// web app's entries (web:<key> in i18n/de.po) and the panel's
// (@tr in the .slint sources vs i18n/mestro.pot). No extractor runs
// here — the .slint files are parsed, so CI needs no tooling.

import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import schema from "./mockSchema.json";
import { parsePo } from "../../scripts/parse-po";
import { generate } from "../../scripts/gen-i18n";

const REPO = join(import.meta.dir, "../../..");
const CATALOGUE = readFileSync(join(REPO, "i18n/de.po"), "utf8");
const GENERATED = readFileSync(new URL("./strings.generated.ts", import.meta.url), "utf8");

const po = parsePo(CATALOGUE);
const webEntries = po.filter((entry) => entry.ctx.startsWith("web:"));
// the panel entries: no context by default (one entry per English
// string), an explicit `@tr("ctx" => …)` context where one word needs
// two German texts — anything outside the web: namespace
const panelEntries = po.filter((entry) => !entry.ctx.startsWith("web:") && entry.msgid !== "");

// `{0}`, `{1}`, `{}` (slint) and `{name}` (web)
const placeholders = (text: string): string[] =>
  [...text.matchAll(/\{[A-Za-z0-9_]*\}/g)].map((match) => match[0]).sort();

const entryId = (entry: { ctx: string; msgid: string }): string =>
  `${entry.ctx}\u0004${entry.msgid}`;
const describeEntry = (entry: { ctx: string; msgid: string }): string =>
  entry.ctx ? `[${entry.ctx}] ${entry.msgid}` : entry.msgid;

const VU_SKIN_FIELD = /^vu\.[a-z0-9-]+\.(info|glow|meters|gradient)$/;

describe("the shared catalogue", () => {
  test("every web entry is translated with matching placeholders", () => {
    expect(webEntries.length).toBeGreaterThan(300);
    for (const entry of webEntries) {
      expect(entry.msgstr, entry.ctx).not.toBe("");
      expect(placeholders(entry.msgstr), entry.ctx).toEqual(placeholders(entry.msgid));
    }
  });

  test("every panel string has a German text with matching placeholders", () => {
    const pot = readFileSync(join(REPO, "i18n/mestro.pot"), "utf8");
    const wanted = new Map(
      parsePo(pot)
        .filter((entry) => entry.msgid !== "")
        .map((entry) => [entryId(entry), entry] as const),
    );
    expect(wanted.size).toBeGreaterThan(150);
    // an explicit context ("May (short)") needs its own translation
    expect([...wanted.values()].some((entry) => entry.ctx !== "")).toBe(true);
    for (const entry of panelEntries) {
      expect(entry.msgstr, describeEntry(entry)).not.toBe("");
      expect(placeholders(entry.msgstr), describeEntry(entry)).toEqual(placeholders(entry.msgid));
      wanted.delete(entryId(entry));
    }
    expect([...wanted.values()].map(describeEntry), "entries missing from i18n/de.po").toEqual([]);
  });

  test("every schema label, help line and option has its German text", () => {
    const de = new Map(
      webEntries.map((entry) => [entry.ctx.slice("web:".length), entry.msgstr] as const),
    );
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
    // the per-skin VU fields are dynamic (the cycle picks the skins)
    // so they share these four labels
    needed.add("settings.vu.info");
    needed.add("settings.vu.glow");
    needed.add("settings.vu.meters");
    needed.add("settings.vu.gradient");
    expect([...needed].filter((key) => !de.has(key))).toEqual([]);
  });

  test("the generated string module is fresh", () => {
    expect(GENERATED).toBe(generate(CATALOGUE));
  });
});

// the .pot must carry exactly the @tr strings of the .slint
// sources (no default translation context: one entry per English
// string). Regenerate it with slint-tr-extractor — see
// docs/development/contributing.md.
describe("the panel .pot", () => {
  const slintSources = (): string[] => {
    const out: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir).sort()) {
        const path = join(dir, name);
        if (statSync(path).isDirectory()) walk(path);
        else if (name.endsWith(".slint")) out.push(path);
      }
    };
    walk(join(REPO, "crates/mestro/ui"));
    return out;
  };

  // no default translation context: one .pot entry per English string
  test("holds exactly the sources' @tr strings", () => {
    const found = new Set<string>();
    for (const path of slintSources()) {
      const source = readFileSync(path, "utf8");
      for (const line of source.split("\n")) {
        for (const match of line.matchAll(/@tr\(/g)) {
          // `@tr("ctx" => "text")`: the context is the first
          // literal, the msgid the second — both must match the .pot
          const unescape = (text: string): string =>
            text
              .replace(/\\u\{([0-9a-f]+)\}/gi, (_, hex: string) =>
                String.fromCodePoint(parseInt(hex, 16)),
              )
              .replace(/\\"/g, '"');
          const after = line.slice((match.index ?? 0) + 4);
          const withCtx = /^"((?:[^"\\]|\\.)*)"\s*=>\s*"((?:[^"\\]|\\.)*)"/.exec(after);
          const plain = /^"((?:[^"\\]|\\.)*)"/.exec(after);
          if (withCtx) {
            found.add(entryId({ ctx: unescape(withCtx[1]), msgid: unescape(withCtx[2]) }));
          } else if (plain) {
            found.add(entryId({ ctx: "", msgid: unescape(plain[1]) }));
          }
        }
      }
    }
    const pot = readFileSync(join(REPO, "i18n/mestro.pot"), "utf8");
    const wanted = new Set(
      parsePo(pot)
        .filter((entry) => entry.msgid !== "")
        .map((entry) => entryId(entry)),
    );
    const show = (id: string): string => {
      const [ctx, msgid] = id.split("\u0004");
      return describeEntry({ ctx: ctx ?? "", msgid: msgid ?? "" });
    };
    const missing = [...wanted].filter((id) => !found.has(id)).map(show);
    const extra = [...found].filter((id) => !wanted.has(id)).map(show);
    expect(missing, "the .pot names strings the sources lack").toEqual([]);
    expect(extra, "the sources have strings the .pot lacks (rerun slint-tr-extractor)").toEqual([]);
  });
});
