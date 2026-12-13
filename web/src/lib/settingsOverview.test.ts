import { describe, expect, test } from "bun:test";
import { activeSectionId, overviewGroups } from "./settingsOverview";

const ALL = [
  "connection",
  "audio",
  "now-playing",
  "vu",
  "home",
  "standby",
  "display",
  "theme",
  "notifications",
  "network",
  "backup",
  "update",
  "diagnostics",
  "reset",
];

describe("overviewGroups", () => {
  test("groups the sections in the planned order", () => {
    // the schema serves them in its own order — the overview does not follow it
    const shuffled = [...ALL].reverse();
    expect(overviewGroups(shuffled)).toEqual([
      { id: "music", sectionIds: ["connection", "audio"] },
      { id: "screen", sectionIds: ["now-playing", "vu", "home", "standby", "display"] },
      { id: "appearance", sectionIds: ["theme", "notifications"] },
      { id: "device", sectionIds: ["network", "backup", "update", "diagnostics", "reset"] },
    ]);
  });

  test("a section this build lacks drops out, an empty group with it", () => {
    const groups = overviewGroups(ALL.filter((id) => !["audio", "update", "backup"].includes(id)));
    expect(groups[0]).toEqual({ id: "music", sectionIds: ["connection"] });
    expect(groups[3].sectionIds).toEqual(["network", "diagnostics", "reset"]);
    const noMusic = overviewGroups(ALL.filter((id) => id !== "connection" && id !== "audio"));
    expect(noMusic.map((group) => group.id)).toEqual(["screen", "appearance", "device"]);
  });

  test("an unknown section from a newer device lands at the end of the screen group", () => {
    const groups = overviewGroups([...ALL, "from-the-future"]);
    expect(groups[1].sectionIds[groups[1].sectionIds.length - 1]).toBe("from-the-future");
  });
});

describe("activeSectionId", () => {
  const groups = overviewGroups(ALL);

  test("exactly the open section", () => {
    expect(activeSectionId(groups, "vu", true)).toBe("vu");
    expect(activeSectionId(groups, "vu", false)).toBe("vu");
  });

  test("the wide layout falls back to the first section, the phone to none", () => {
    expect(activeSectionId(groups, null, true)).toBe("connection");
    expect(activeSectionId(groups, null, false)).toBeNull();
  });

  test("an unknown or unavailable section is not open", () => {
    expect(activeSectionId(groups, "nope", true)).toBe("connection");
    expect(activeSectionId(groups, "nope", false)).toBeNull();
    expect(activeSectionId([], null, true)).toBeNull();
  });
});
