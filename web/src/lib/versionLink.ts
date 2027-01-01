// the About page's version and build rows. The device's version
// string is `<crate version> (<git describe>)`, plain when git was
// unavailable (crates/mestro/src/lib.rs). The crate version names
// the release, the describe part the exact commit.

export const REPO_URL = "https://github.com/davidborzek/mestro";
export const REPO_SLUG = REPO_URL.replace("https://github.com/", "");

// commits since the tag: `v0.1.0-alpha.1-20-g1774a17`
const SINCE_TAG = /^(v\S+)-(\d+)-g([0-9a-f]{7,40})$/;
const ON_TAG = /^v\S+$/;
const BARE_HASH = /^[0-9a-f]{7,40}$/;
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;

export type BuildInfo = {
  // the short version, e.g. "0.1.0-alpha.1"
  version: string;
  // its release page, null when the version is not a release
  // (no semver) — a dev build still names the release it is after
  releaseHref: string | null;
  // the build: the short commit ("7368522", "7368522-dirty"), the
  // tag for a build exactly on it, empty for a plain version
  build: string;
  // the commit page of the exact build, null for a plain, dirty or
  // unparseable describe
  commitHref: string | null;
};

export function buildInfo(raw: string): BuildInfo {
  const match = /^(.*?)\s*(?:\(([^()]+)\))?\s*$/.exec(raw.trim());
  const version = (match?.[1] ?? "").trim();
  const described = (match?.[2] ?? "").trim();
  const releaseHref = SEMVER.test(version) ? `${REPO_URL}/releases/tag/v${version}` : null;
  return { version, releaseHref, build: shortBuild(described), commitHref: commitOf(described) };
}

// the describe without what the version row already says: the
// hash alone (dirty marker kept); a build on the tag is the tag
function shortBuild(described: string): string {
  const dirty = described.endsWith("-dirty");
  const clean = dirty ? described.slice(0, -"-dirty".length) : described;
  const sinceTag = SINCE_TAG.exec(clean);
  const short = sinceTag ? sinceTag[3] : clean;
  return dirty ? `${short}-dirty` : short;
}

// the commit page for a describe: after the tag, a bare hash, or
// the tag itself; a dirty tree identifies nothing
function commitOf(build: string): string | null {
  if (!build || build.endsWith("-dirty")) return null;
  const sinceTag = SINCE_TAG.exec(build);
  if (sinceTag) return `${REPO_URL}/commit/${sinceTag[3]}`;
  if (BARE_HASH.test(build)) return `${REPO_URL}/commit/${build}`;
  if (ON_TAG.test(build)) return `${REPO_URL}/releases/tag/${build}`;
  return null;
}
