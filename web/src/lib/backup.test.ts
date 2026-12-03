import { describe, expect, test } from "bun:test";
import {
  backupFilename,
  DEFAULT_EXTENSIONS,
  downloadAllowed,
  downloadBackup,
  encodePassword,
  inspectBackup,
  plainWarningVisible,
  suggestPassword,
  type FetchLike,
} from "./backup";

describe("DEFAULT_EXTENSIONS", () => {
  test("the checkbox starts checked: extensions ride along", () => {
    expect(DEFAULT_EXTENSIONS).toBe(true);
  });
});

describe("suggestPassword", () => {
  test("picks four groups of five Crockford base32 characters", () => {
    expect(
      suggestPassword(
        new Uint8Array([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19]),
      ),
    ).toBe("01234-56789-ABCDE-FGHJK");
  });

  test("masks five bits per character, so every byte stays in range", () => {
    const suggestion = suggestPassword(new Uint8Array(20).fill(255));
    expect(suggestion).toBe("ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ");
    expect(suggestion).not.toMatch(/[ILUO]/);
  });

  test("the default draw is 20 bytes (100 bits)", () => {
    const suggestion = suggestPassword(new Uint8Array(20));
    expect(suggestion).toMatch(/^[0-9A-Z]{5}(-[0-9A-Z]{5}){3}$/);
  });
});

describe("encodePassword", () => {
  test("ASCII passwords pass through as base64", () => {
    expect(encodePassword("correct horse")).toBe("Y29ycmVjdCBob3JzZQ==");
  });

  test("non-ASCII passwords travel as their UTF-8 bytes", () => {
    // "🔑"
    expect(encodePassword("🔑")).toBe("8J+UkQ==");
  });
});

describe("download gating", () => {
  test("an empty password without the explicit choice is not allowed", () => {
    expect(downloadAllowed("", false)).toBe(false);
    expect(downloadAllowed("  ", false)).toBe(false);
  });

  test("a password or the explicit choice allows the download", () => {
    expect(downloadAllowed("amber-anchor", false)).toBe(true);
    // the explicit choice is the only way to a plain backup
    expect(downloadAllowed("", true)).toBe(true);
  });

  test("the plain-file warning follows the choice, not the password", () => {
    expect(plainWarningVisible(true)).toBe(true);
    expect(plainWarningVisible(false)).toBe(false);
  });
});

describe("backupFilename", () => {
  test("takes the player's attachment name", () => {
    expect(backupFilename('attachment; filename="mestro-backup-a8724d0c4171.tar.age"')).toBe(
      "mestro-backup-a8724d0c4171.tar.age",
    );
  });

  test("falls back to a fixed name without a usable header", () => {
    expect(backupFilename(null)).toBe("mestro-backup.tar.age");
    expect(backupFilename('attachment; filename="../../etc/passwd"')).toBe("mestro-backup.tar.age");
  });
});

describe("downloadBackup", () => {
  test("sends the password as a header and the extensions flag", async () => {
    const seen: { url: string; headers: Record<string, string> }[] = [];
    const fetchLike: FetchLike = async (url, init) => {
      seen.push({ url, headers: (init?.headers ?? {}) as Record<string, string> });
      return new Response("the-archive", {
        status: 200,
        headers: {
          "content-disposition": 'attachment; filename="mestro-backup-x1.tar.age"',
        },
      });
    };
    const file = await downloadBackup(
      { password: "amber-anchor", withoutPassword: false, extensions: true },
      fetchLike,
    );
    expect(file.name).toBe("mestro-backup-x1.tar.age");
    expect(await file.blob.text()).toBe("the-archive");
    expect(seen[0].url).toBe("/backup?extensions=1");
    expect(seen[0].headers["X-Password"]).toBe(encodePassword("amber-anchor"));
  });

  test("a plain download sends no password and no flag", async () => {
    const seen: { url: string; headers: Record<string, string> }[] = [];
    const fetchLike: FetchLike = async (url, init) => {
      seen.push({ url, headers: (init?.headers ?? {}) as Record<string, string> });
      return new Response("the-archive", { status: 200 });
    };
    await downloadBackup({ password: "", withoutPassword: true, extensions: false }, fetchLike);
    expect(seen[0].url).toBe("/backup");
    expect(seen[0].headers["X-Password"]).toBeUndefined();
  });

  test("an error status is a readable error", async () => {
    const fetchLike: FetchLike = async () => new Response("pairing required", { status: 401 });
    await expect(
      downloadBackup({ password: "x", withoutPassword: false, extensions: false }, fetchLike),
    ).rejects.toThrow("pairing required");
  });
});

describe("inspectBackup", () => {
  const file = new Blob(["the-archive"]);

  test("a 200 is the summary", async () => {
    const fetchLike: FetchLike = async () =>
      new Response(
        JSON.stringify({
          created: "2026-06-01T12:00:00+02:00",
          mestro: "0.1.0 (abc1234)",
          device: "a8724d0c4171",
          extensions: true,
          files: 14,
          bytes: 238,
          restarting: false,
        }),
        { status: 200 },
      );
    const outcome = await inspectBackup(file, "amber-anchor", fetchLike);
    expect(outcome.kind).toBe("summary");
    if (outcome.kind === "summary") {
      expect(outcome.summary.mestro).toBe("0.1.0 (abc1234)");
      expect(outcome.summary.files).toBe(14);
      expect(outcome.summary.extensions).toBe(true);
    }
  });

  test("a 422 asks for the password, a 403 says it is wrong", async () => {
    const required: FetchLike = async () => new Response("", { status: 422 });
    expect((await inspectBackup(file, "", required)).kind).toBe("passwordRequired");
    const wrong: FetchLike = async () => new Response("wrong password", { status: 403 });
    expect((await inspectBackup(file, "nope", wrong)).kind).toBe("wrongPassword");
  });

  test("anything else is an error with the player's message", async () => {
    const fetchLike: FetchLike = async () =>
      new Response('not a usable backup: "evil" is not part of a mestro backup', { status: 400 });
    const outcome = await inspectBackup(file, "", fetchLike);
    expect(outcome).toEqual({
      kind: "error",
      message: 'not a usable backup: "evil" is not part of a mestro backup',
    });
  });
});
