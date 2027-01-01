import { describe, expect, test } from "bun:test";
import { parsePo, unescapePo } from "./parse-po";

describe("unescapePo", () => {
  test("resolves the gettext escapes", () => {
    expect(unescapePo('a\\nb\\tc\\rd\\"e\\\\f')).toBe('a\nb\tc\rd"e\\f');
  });

  test("an escaped backslash before n or t stays a backslash and a letter", () => {
    expect(unescapePo("\\\\n")).toBe("\\n");
    expect(unescapePo("\\\\t")).toBe("\\t");
    expect(unescapePo("\\\\\\n")).toBe("\\\n");
  });

  test("leaves unknown escapes as written", () => {
    expect(unescapePo("\\q \\u{1F600}")).toBe("\\q \\u{1F600}");
  });
});

describe("parsePo", () => {
  test("reads a multi-line msgctxt, msgid and msgstr", () => {
    const [entry] = parsePo(
      [
        "#: a.slint:1",
        'msgctxt ""',
        '"May "',
        '"(short)"',
        'msgid ""',
        '"Line one "',
        '"line two"',
        'msgstr ""',
        '"Zeile eins "',
        '"Zeile zwei"',
      ].join("\n"),
    );
    expect(entry).toEqual({
      ctx: "May (short)",
      msgid: "Line one line two",
      msgstr: "Zeile eins Zeile zwei",
      refs: ["a.slint:1"],
    });
  });

  test("an entry without msgctxt has an empty context", () => {
    const entries = parsePo(
      'msgid "Hello"\nmsgstr "Hallo"\n\nmsgctxt "web:x"\nmsgid "Y"\nmsgstr "Z"\n',
    );
    expect(entries.map((entry) => [entry.ctx, entry.msgid, entry.msgstr])).toEqual([
      ["", "Hello", "Hallo"],
      ["web:x", "Y", "Z"],
    ]);
  });

  test("keeps an escaped backslash before n in a translation", () => {
    const [entry] = parsePo('msgid "Path"\nmsgstr "C:\\\\new\\\\table"\n');
    expect(entry.msgstr).toBe("C:\\new\\table");
  });

  test("reads the header entry with its continuation lines", () => {
    const [header] = parsePo('msgid ""\nmsgstr ""\n"Language: de\\n"\n"Plural-Forms: x\\n"\n');
    expect(header.msgid).toBe("");
    expect(header.msgstr).toBe("Language: de\nPlural-Forms: x\n");
  });
});
