// the About page's build link. The device's version string is
// `<crate version> (<git describe>)`, plain when git was
// unavailable (crates/mestro/src/lib.rs) — the describe part
// identifies the exact build on GitHub unless it is dirty.

export const REPO_URL = "https://github.com/davidborzek/mestro";
export const REPO_SLUG = REPO_URL.replace("https://github.com/", "");

// commits since the tag: `v0.1.0-alpha.1-20-g1774a17`
const SINCE_TAG = /^v\S+-(\d+)-g([0-9a-f]{7,40})$/;
const ON_TAG = /^v\S+$/;
const BARE_HASH = /^[0-9a-f]{7,40}$/;

// the GitHub page of the exact build, or null for a plain or
// unparseable version (a dirty build identifies nothing)
export function versionLink(version: string): string | null {
  const described = /\(([^()]+)\)\s*$/.exec(version)?.[1] ?? "";
  if (!described || described.endsWith("-dirty")) return null;
  const sinceTag = SINCE_TAG.exec(described);
  if (sinceTag) return `${REPO_URL}/commit/${sinceTag[2]}`;
  if (BARE_HASH.test(described)) return `${REPO_URL}/commit/${described}`;
  if (ON_TAG.test(described)) return `${REPO_URL}/releases/tag/${described}`;
  return null;
}
