// a small gettext .po reader — the same file format the panel
// bundle and the extractor speak. Purely textual, DOM-free, so
// the generator and the bun tests share it.

export interface PoEntry {
  // "" for the header entry, "web:<key>" for the web app's strings
  ctx: string;
  msgid: string;
  msgstr: string;
  // the entry's leading "#: " reference lines
  refs: string[];
}

const ESCAPES: Record<string, string> = { "\\": "\\", '"': '"', n: "\n", t: "\t", r: "\r" };

// one pass, left to right: `\\n` is a backslash then an n, never a
// newline. Unknown escapes stay as written
export function unescapePo(text: string): string {
  let out = "";
  for (let i = 0; i < text.length; i++) {
    const char = text[i];
    const next = text[i + 1];
    if (char === "\\" && next !== undefined && next in ESCAPES) {
      out += ESCAPES[next];
      i++;
    } else {
      out += char;
    }
  }
  return out;
}

// a quoted literal's content (without the quotes), unescaped
function unquote(quoted: string): string {
  const trimmed = quoted.trim();
  const inner = trimmed.startsWith('"') ? trimmed.slice(1, -1) : trimmed;
  return unescapePo(inner);
}

// a keyword line (`msgctxt "…"`, `msgid "…"`, `msgstr "…"`) plus its
// continuation lines, concatenated (gettext line wrapping)
function readField(
  lines: string[],
  start: number,
  keyword: string,
): { text: string; next: number } {
  let text = unquote(lines[start].slice(keyword.length));
  let i = start + 1;
  while (i < lines.length && lines[i].trimStart().startsWith('"')) {
    text += unquote(lines[i]);
    i++;
  }
  return { text, next: i };
}

export function parsePo(source: string): PoEntry[] {
  const entries: PoEntry[] = [];
  const lines = source.split("\n");
  let i = 0;
  while (i < lines.length) {
    while (i < lines.length && lines[i].trim() === "") i++;
    if (i >= lines.length) break;
    let ctx = "";
    let msgid = "";
    let msgstr = "";
    const refs: string[] = [];
    while (i < lines.length && lines[i].startsWith("#")) {
      if (lines[i].startsWith("#:")) refs.push(lines[i].slice(2).trim());
      i++;
    }
    while (i < lines.length && lines[i].trim() !== "") {
      const line = lines[i];
      const field = line.startsWith("msgctxt ")
        ? "msgctxt"
        : line.startsWith("msgid ")
          ? "msgid"
          : line.startsWith("msgstr ")
            ? "msgstr"
            : null;
      if (field === null) {
        i++;
        continue;
      }
      const { text, next } = readField(lines, i, field);
      if (field === "msgctxt") ctx = text;
      else if (field === "msgid") msgid = text;
      else msgstr = text;
      i = next;
    }
    entries.push({ ctx, msgid, msgstr, refs });
  }
  return entries;
}
