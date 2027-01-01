import { describe, expect, test } from "bun:test";
import {
  addSshKey,
  fetchSshStatus,
  keyTypeName,
  looksLikeKeyLine,
  removeSshKey,
  setSshEnabled,
  shortFingerprint,
  type SshSend,
} from "./ssh";

describe("looksLikeKeyLine", () => {
  test("takes the key types the device allows", () => {
    expect(looksLikeKeyLine("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA user@example")).toBe(true);
    expect(looksLikeKeyLine("  ssh-rsa AAAAB3NzaC1yc2EAA  \n")).toBe(true);
    expect(looksLikeKeyLine("sk-ssh-ed25519@openssh.com AAAAC3NzaC1lZDI1NTE5AAAA token")).toBe(
      true,
    );
  });

  test("refuses everything the device would refuse anyway", () => {
    // options are not supported, the type must come first
    expect(looksLikeKeyLine('command="/bin/sh" ssh-ed25519 AAAA user')).toBe(false);
    expect(looksLikeKeyLine("ssh-dss AAAAC3NzaC1kc3MAAA user")).toBe(false);
    expect(looksLikeKeyLine("")).toBe(false);
    expect(looksLikeKeyLine("ssh-ed25519")).toBe(false);
    expect(looksLikeKeyLine("just some words")).toBe(false);
  });
});

describe("shortFingerprint", () => {
  test("shows the first 12 base64 characters", () => {
    expect(shortFingerprint("SHA256:BL+1kCc0oNDlL5ZGxeOeo88sEG17JgXiR3AmAys70+4")).toBe(
      "BL+1kCc0oNDl…",
    );
  });

  test("leaves a short one alone and drops the prefix", () => {
    expect(shortFingerprint("SHA256:short")).toBe("short");
    expect(shortFingerprint("SHA256:abcdefghijkl")).toBe("abcdefghijkl");
  });
});

// the op sends: the request reaches the wire as typed, the reply
// comes back as the caller's data
function recordingSend(): { send: SshSend; requests: string[] } {
  const requests: string[] = [];
  return {
    requests,
    send: (async (request) => {
      requests.push(JSON.stringify(request));
      return { enabled: true, running: false, keys: [], unknown_lines: 0 };
    }) as SshSend,
  };
}

describe("the op sends", () => {
  test("status, add, remove and the switch map onto the wire", async () => {
    const { send, requests } = recordingSend();
    await fetchSshStatus(send);
    await addSshKey(send, "ssh-ed25519 AAAA user@example");
    await removeSshKey(send, "SHA256:BL+1");
    await setSshEnabled(send, false);
    await setSshEnabled(send, true);
    expect(requests).toEqual([
      '{"op":"ssh","action":"status"}',
      '{"op":"ssh","action":"add","key":"ssh-ed25519 AAAA user@example"}',
      '{"op":"ssh","action":"remove","fingerprint":"SHA256:BL+1"}',
      '{"op":"ssh","action":"disable"}',
      '{"op":"ssh","action":"enable"}',
    ]);
  });
});

describe("keyTypeName", () => {
  test("names the key types the way people call them", () => {
    expect(keyTypeName("ssh-ed25519")).toBe("Ed25519");
    expect(keyTypeName("ssh-rsa")).toBe("RSA");
    expect(keyTypeName("ecdsa-sha2-nistp384")).toBe("ECDSA");
    expect(keyTypeName("sk-ssh-ed25519@openssh.com")).toBe("Ed25519-SK");
    expect(keyTypeName("sk-ecdsa-sha2-nistp256@openssh.com")).toBe("ECDSA-SK");
    expect(keyTypeName("something-new")).toBe("something-new");
  });
});
