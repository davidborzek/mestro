import { describe, expect, test } from "bun:test";
import { buildInfo, REPO_SLUG, REPO_URL } from "./versionLink";

const RELEASE = `${REPO_URL}/releases/tag/v0.1.0-alpha.1`;

describe("buildInfo", () => {
  test("a build after the release: the version links the release, the build its commit", () => {
    expect(buildInfo("0.1.0-alpha.1 (v0.1.0-alpha.1-6-g7368522)")).toEqual({
      version: "0.1.0-alpha.1",
      releaseHref: RELEASE,
      build: "7368522",
      commitHref: `${REPO_URL}/commit/7368522`,
    });
  });

  test("a build exactly on the tag links the release twice", () => {
    expect(buildInfo("0.1.0 (v0.1.0)")).toEqual({
      version: "0.1.0",
      releaseHref: `${REPO_URL}/releases/tag/v0.1.0`,
      build: "v0.1.0",
      commitHref: `${REPO_URL}/releases/tag/v0.1.0`,
    });
  });

  test("a bare hash links its commit", () => {
    expect(buildInfo("0.1.0 (abc1234)")).toMatchObject({
      build: "abc1234",
      commitHref: `${REPO_URL}/commit/abc1234`,
    });
  });

  test("a dirty build keeps its release link, not a commit one", () => {
    const info = buildInfo("0.1.0-alpha.1 (v0.1.0-alpha.1-20-g1774a17-dirty)");
    expect(info.releaseHref).toBe(RELEASE);
    expect(info.build).toBe("1774a17-dirty");
    expect(info.commitHref).toBeNull();
  });

  test("a plain version has no build", () => {
    expect(buildInfo("0.1.0")).toEqual({
      version: "0.1.0",
      releaseHref: `${REPO_URL}/releases/tag/v0.1.0`,
      build: "",
      commitHref: null,
    });
  });

  test("anything unparseable links nothing", () => {
    expect(buildInfo("0.1.0-mock").releaseHref).toBe(`${REPO_URL}/releases/tag/v0.1.0-mock`);
    expect(buildInfo("dev (not a describe)")).toEqual({
      version: "dev",
      releaseHref: null,
      build: "not a describe",
      commitHref: null,
    });
    expect(buildInfo("").releaseHref).toBeNull();
  });

  test("the slug is the URL's github path", () => {
    expect(REPO_SLUG).toBe("davidborzek/mestro");
  });
});
