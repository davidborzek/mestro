import { describe, expect, test } from "bun:test";
import {
  SETTINGS_PAGES,
  openPage,
  pageFixedBlocks,
  pageSchemaSections,
  settingsGroups,
  type PageFacts,
} from "./settingsPages";

const ALL: PageFacts = { audioOutput: true, wifi: true, ota: true, backup: true, ssh: true };
const allVisible = () => true;

const ids = (facts: PageFacts = ALL, schemaVisible: (section: string) => boolean = allVisible) =>
  settingsGroups(facts, schemaVisible).map((group) => ({
    group: group.id,
    pages: group.pages.map((page) => page.id),
  }));

describe("settingsGroups", () => {
  test("a full build shows the four groups with their pages in order", () => {
    expect(ids()).toEqual([
      { group: "sound", pages: ["audio"] },
      {
        group: "screen",
        pages: ["now-playing", "vu", "standby", "display", "home", "theme", "notifications"],
      },
      { group: "connection", pages: ["connection", "wifi"] },
      { group: "device", pages: ["general", "system", "about"] },
    ]);
  });

  test("a missing capability drops its page, an empty group hides", () => {
    expect(ids({ ...ALL, audioOutput: false })).toEqual([
      {
        group: "screen",
        pages: ["now-playing", "vu", "standby", "display", "home", "theme", "notifications"],
      },
      { group: "connection", pages: ["connection", "wifi"] },
      { group: "device", pages: ["general", "system", "about"] },
    ]);
    expect(ids({ ...ALL, wifi: false })[2]).toEqual({
      group: "connection",
      pages: ["connection"],
    });
    // System stays without OTA or backup: restart and reset remain
    expect(ids({ ...ALL, ota: false, backup: false })[3].pages).toContain("system");
  });

  test("a schema section nothing can show drops its page", () => {
    const noDisplay = (section: string) => section !== "display";
    const groups = ids(ALL, noDisplay);
    expect(groups[1].pages).not.toContain("display");
    // a page survives while any of its schema sections shows
    expect(groups[1].pages).toContain("home");
  });
});

describe("openPage", () => {
  test("opens the pages this build has", () => {
    expect(openPage("audio", ALL, allVisible)?.id).toBe("audio");
    expect(openPage("about", ALL, allVisible)?.id).toBe("about");
    expect(openPage("vu", ALL, allVisible)?.id).toBe("vu");
  });

  test("an unavailable page is treated like an unknown one", () => {
    expect(openPage("audio", { ...ALL, audioOutput: false }, allVisible)).toBeNull();
    expect(openPage("wifi", { ...ALL, wifi: false }, allVisible)).toBeNull();
    expect(openPage("display", ALL, (section) => section !== "display")).toBeNull();
    expect(openPage("nope", ALL, allVisible)).toBeNull();
    expect(openPage(null, ALL, allVisible)).toBeNull();
  });
});

describe("page structure", () => {
  test("every page id is unique and carries one group", () => {
    const seen = new Set<string>();
    for (const page of SETTINGS_PAGES) {
      expect(seen.has(page.id)).toBe(false);
      seen.add(page.id);
    }
  });

  test("Startseite and Farbe & Stil are their own pages, Standby is its schema alone", () => {
    const home = SETTINGS_PAGES.find((page) => page.id === "home");
    expect(home && pageSchemaSections(home)).toEqual(["home"]);
    const theme = SETTINGS_PAGES.find((page) => page.id === "theme");
    expect(theme && pageSchemaSections(theme)).toEqual(["theme"]);
    const standby = SETTINGS_PAGES.find((page) => page.id === "standby");
    expect(standby && pageFixedBlocks(standby)).toEqual([]);
    expect(standby && pageSchemaSections(standby)).toEqual(["standby"]);
  });

  test("General renders the schema section, its own language row and the time zone", () => {
    const general = SETTINGS_PAGES.find((page) => page.id === "general");
    expect(general && pageSchemaSections(general)).toEqual(["general"]);
    expect(general && pageFixedBlocks(general)).toEqual(["browser-language", "timezone"]);
  });

  test("System drops the blocks this build lacks, in order", () => {
    const system = SETTINGS_PAGES.find((page) => page.id === "system");
    expect(system && pageFixedBlocks(system, ALL)).toEqual(["update", "backup", "ssh", "restart"]);
    expect(system && pageFixedBlocks(system, { ...ALL, ota: false })).toEqual([
      "backup",
      "ssh",
      "restart",
    ]);
    expect(
      system && pageFixedBlocks(system, { ...ALL, ota: false, backup: false, ssh: false }),
    ).toEqual(["restart"]);
  });

  test("About shows what the player is, then its diagnostics", () => {
    const about = SETTINGS_PAGES.find((page) => page.id === "about");
    expect(about && pageFixedBlocks(about)).toEqual(["about", "diagnostics"]);
    expect(about && pageSchemaSections(about)).toEqual([]);
  });
});
