import { describe, expect, test } from "bun:test";
import { REPO_SLUG, REPO_URL, versionLink } from "./versionLink";

const RELEASE = `${REPO_URL}/releases/tag/v0.1.0-alpha.1`;

describe("versionLink", () => {
  test("a describe exactly on the tag links the release", () => {
    expect(versionLink("0.1.0-alpha.1 (v0.1.0-alpha.1)")).toBe(RELEASE);
    expect(versionLink("0.1.0 (v0.1.0)")).toBe(`${REPO_URL}/releases/tag/v0.1.0`);
  });

  test("commits since the tag link their commit", () => {
    expect(versionLink("0.1.0-alpha.1 (v0.1.0-alpha.1-20-g1774a17)")).toBe(
      `${REPO_URL}/commit/1774a17`,
    );
  });

  test("a bare hash links its commit", () => {
    expect(versionLink("0.1.0 (abc1234)")).toBe(`${REPO_URL}/commit/abc1234`);
    expect(versionLink("0.1.0 (1774a17c0ffee0d357a2beef1234567890abcdef)")).toBe(
      `${REPO_URL}/commit/1774a17c0ffee0d357a2beef1234567890abcdef`,
    );
  });

  test("a dirty or unparseable version links nothing", () => {
    expect(versionLink("0.1.0-dirty")).toBeNull();
    expect(versionLink("0.1.0 (v0.1.0-dirty)")).toBeNull();
    expect(versionLink("0.1.0 (abc1234-dirty)")).toBeNull();
    expect(versionLink("0.1.0-alpha.1 (v0.1.0-alpha.1-20-g1774a17-dirty)")).toBeNull();
    expect(versionLink("0.1.0")).toBeNull();
    expect(versionLink("0.1.0 (not a describe)")).toBeNull();
    expect(versionLink("")).toBeNull();
  });

  test("the slug is the URL's github path", () => {
    expect(REPO_SLUG).toBe("davidborzek/mestro");
  });
});
