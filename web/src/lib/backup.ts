// the Backup section's logic: the password suggestion, the
// download options and the inspect/restore flow against the
// player's /backup endpoints. DOM-free — the component owns the
// upload progress and the file picker.

export type FetchLike = (url: string, init?: RequestInit) => Promise<Response>;

// Crockford base32 — no I, L, O, U (read aloud without confusion)
const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

// four groups of five characters, 100 bits: each byte picks one of
// the 32 characters by masking its low 5 bits — no modulo bias.
// Takes the randomness in so the test is deterministic
export function suggestPassword(
  random: Uint8Array = crypto.getRandomValues(new Uint8Array(20)),
): string {
  const chars = Array.from(random, (byte) => CROCKFORD[byte & 0x1f]);
  return [0, 5, 10, 15].map((at) => chars.slice(at, at + 5).join("")).join("-");
}

// the passphrase for the wire: HTTP headers carry ASCII only, so
// the UTF-8 bytes travel base64-encoded (the player decodes)
export function encodePassword(password: string): string {
  const bytes = new TextEncoder().encode(password);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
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

// the owner's call: extensions ride along by default — the
// checkbox starts checked; uncheck it for a small settings-only
// archive
export const DEFAULT_EXTENSIONS = true;

// the archive download: a Blob plus the attachment's name
export async function downloadBackup(
  options: DownloadOptions,
  fetchLike: FetchLike = (url, init) => fetch(url, init),
): Promise<{ name: string; blob: Blob }> {
  const headers: Record<string, string> = {};
  if (!options.withoutPassword) {
    headers["X-Password"] = encodePassword(options.password);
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
    headers["X-Password"] = encodePassword(password);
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
