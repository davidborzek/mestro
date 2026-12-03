// the Backup section's logic: the password suggestion, the
// download options and the inspect/restore flow against the
// player's /backup endpoints. DOM-free — the component owns the
// upload progress and the file picker.

export type FetchLike = (url: string, init?: RequestInit) => Promise<Response>;

// the suggestion's word list: short, easy to read aloud, no
// near-identical pairs — a password, not localizable text
const WORDS = [
  "amber",
  "anchor",
  "apple",
  "autumn",
  "bamboo",
  "beacon",
  "blossom",
  "brass",
  "breeze",
  "bridge",
  "canyon",
  "cedar",
  "chorus",
  "copper",
  "coral",
  "crimson",
  "dahlia",
  "dawn",
  "denim",
  "ember",
  "fable",
  "falcon",
  "fern",
  "flint",
  "garnet",
  "ginger",
  "glacier",
  "harbor",
  "hazel",
  "indigo",
  "ivory",
  "jasper",
  "jungle",
  "lagoon",
  "lantern",
  "lilac",
  "linen",
  "mango",
  "maple",
  "marble",
  "meadow",
  "mellow",
  "nectar",
  "nimbus",
  "onyx",
  "opal",
  "orbit",
  "pebble",
  "plum",
  "poppy",
  "quartz",
  "raven",
  "reef",
  "ripple",
  "saffron",
  "slate",
  "sonnet",
  "spruce",
  "thistle",
  "umber",
  "velvet",
  "willow",
  "zenith",
];

// four words from the list, joined with dashes — the prefill the
// user can copy or replace. Takes the randomness in so the test
// is deterministic
export function suggestPassword(
  random: Uint8Array = crypto.getRandomValues(new Uint8Array(4)),
): string {
  return Array.from(random, (byte) => WORDS[byte % WORDS.length]).join("-");
}

// the download button's gate: an explicit password, or the
// explicit "without password" choice
export function downloadAllowed(password: string, withoutPassword: boolean): boolean {
  return withoutPassword || password.trim().length > 0;
}

// the "without password" warning is only shown for that choice
export function plainWarningVisible(withoutPassword: boolean): boolean {
  return withoutPassword;
}

const FALLBACK_NAME = "mestro-backup.tar.age";

// the attachment name the player suggests, only when it is a
// plain file name (a header must never pick a path)
export function backupFilename(contentDisposition: string | null): string {
  const match = contentDisposition?.match(/filename="([A-Za-z0-9._-]+)"/);
  const name = match?.[1];
  return name && !name.startsWith(".") ? name : FALLBACK_NAME;
}

export type DownloadOptions = {
  // empty + withoutPassword = a plain backup
  password: string;
  withoutPassword: boolean;
  extensions: boolean;
};

// the archive download: a Blob plus the attachment's name
export async function downloadBackup(
  options: DownloadOptions,
  fetchLike: FetchLike = (url, init) => fetch(url, init),
): Promise<{ name: string; blob: Blob }> {
  const headers: Record<string, string> = {};
  if (!options.withoutPassword) {
    headers["X-Password"] = options.password;
  }
  const extensions = options.extensions ? "?extensions=1" : "";
  const response = await fetchLike(`/backup${extensions}`, { headers });
  if (!response.ok) {
    const text = (await response.text()).trim();
    throw new Error(text || `HTTP ${response.status}`);
  }
  return {
    name: backupFilename(response.headers.get("content-disposition")),
    blob: await response.blob(),
  };
}

// what the manifest summary reports
export type BackupSummary = {
  created: string;
  mestro: string;
  device: string;
  extensions: boolean;
  files: number;
  bytes: number;
};

export type InspectOutcome =
  | { kind: "summary"; summary: BackupSummary }
  | { kind: "passwordRequired" }
  | { kind: "wrongPassword" }
  | { kind: "error"; message: string };

// one inspect round: POST the archive to /backup/inspect with the
// password the user gave (none first — the 422 asks for it). The
// player validates fully; nothing is written
export async function inspectBackup(
  file: Blob,
  password: string,
  fetchLike: FetchLike = (url, init) => fetch(url, init),
): Promise<InspectOutcome> {
  const headers: Record<string, string> = {};
  if (password) {
    headers["X-Password"] = password;
  }
  const response = await fetchLike("/backup/inspect", {
    method: "POST",
    headers,
    body: file,
  });
  if (response.ok) {
    return { kind: "summary", summary: (await response.json()) as BackupSummary };
  }
  if (response.status === 422) {
    return { kind: "passwordRequired" };
  }
  if (response.status === 403) {
    return { kind: "wrongPassword" };
  }
  const text = (await response.text()).trim();
  return { kind: "error", message: text || `HTTP ${response.status}` };
}
