// the SSH section's logic: the fingerprint shortening, the cheap
// pre-check of a pasted key line and the op sends. DOM-free — the
// component owns the state.

import type { SshOp, SshStatusData } from "./protocol";

export type { SshKeyInfo, SshStatusData } from "./protocol";

export type SshSend = (request: { op: "ssh" } & SshOp) => Promise<unknown>;

// the key types the device accepts (mirrors the allow-list in
// crates/mestro-os/src/ssh.rs)
const KEY_TYPES = [
  "ssh-ed25519",
  "ecdsa-sha2-nistp256",
  "ecdsa-sha2-nistp384",
  "ecdsa-sha2-nistp521",
  "ssh-rsa",
  "sk-ssh-ed25519@openssh.com",
  "sk-ecdsa-sha2-nistp256@openssh.com",
];

// the device's first words about a refused line — the UI shows its
// own hint and lets the round-trip say the rest
export function looksLikeKeyLine(text: string): boolean {
  const words = text.trim().split(/\s+/);
  const type = words[0];
  return words.length >= 2 && type !== undefined && KEY_TYPES.includes(type);
}

// the short fingerprint a key row shows: `SHA256:BL+1kCc0…` — the
// full one is the remove op's handle and stays in the state
export function shortFingerprint(fingerprint: string): string {
  const tail = fingerprint.replace(/^SHA256:/, "");
  return tail.length <= 12 ? tail : `${tail.slice(0, 12)}…`;
}

// the key type as people call it: `ssh-ed25519` → Ed25519
export function keyTypeName(type: string): string {
  if (type.startsWith("sk-")) return type.includes("ed25519") ? "Ed25519-SK" : "ECDSA-SK";
  if (type === "ssh-ed25519") return "Ed25519";
  if (type === "ssh-rsa") return "RSA";
  if (type.startsWith("ecdsa-")) return "ECDSA";
  return type;
}

export async function fetchSshStatus(send: SshSend): Promise<SshStatusData> {
  return (await send({ op: "ssh", action: "status" })) as SshStatusData;
}

export async function addSshKey(send: SshSend, key: string): Promise<void> {
  await send({ op: "ssh", action: "add", key });
}

export async function removeSshKey(send: SshSend, fingerprint: string): Promise<void> {
  await send({ op: "ssh", action: "remove", fingerprint });
}

export async function setSshEnabled(send: SshSend, enabled: boolean): Promise<void> {
  await send(enabled ? { op: "ssh", action: "enable" } : { op: "ssh", action: "disable" });
}
