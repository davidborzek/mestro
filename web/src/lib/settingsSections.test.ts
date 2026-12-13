import { describe, expect, test } from "bun:test";
import {
  availableDeviceSections,
  openDeviceSection,
  systemSummaryText,
  type DeviceSectionFacts,
} from "./settingsSections";

const full: DeviceSectionFacts = {
  audioOutput: true,
  timezone: true,
  wifi: true,
  backup: true,
  ota: true,
};
const bare: DeviceSectionFacts = {
  audioOutput: false,
  timezone: false,
  wifi: false,
  backup: false,
  ota: false,
};

describe("availableDeviceSections", () => {
  test("a full build lists every device section in order", () => {
    expect(availableDeviceSections(full)).toEqual([
      "audio",
      "network",
      "backup",
      "update",
      "diagnostics",
      "reset",
    ]);
  });

  test("a bare build keeps diagnostics and reset (the restart is always there)", () => {
    expect(availableDeviceSections(bare)).toEqual(["diagnostics", "reset"]);
  });

  test("network needs the wifi lane or the timezone picker", () => {
    expect(availableDeviceSections({ ...bare, wifi: true })).toContain("network");
    expect(availableDeviceSections({ ...bare, timezone: true })).toContain("network");
    expect(availableDeviceSections(bare)).not.toContain("network");
  });

  test("audio, backup and update follow their capability", () => {
    expect(availableDeviceSections({ ...bare, audioOutput: true })).toContain("audio");
    expect(availableDeviceSections({ ...bare, backup: true })).toContain("backup");
    expect(availableDeviceSections({ ...bare, ota: true })).toContain("update");
  });
});

describe("openDeviceSection", () => {
  test("opens the device sections this build has", () => {
    for (const id of ["audio", "network", "backup", "update", "diagnostics", "reset"]) {
      expect(openDeviceSection(id, full)).toBe(id as never);
    }
  });

  test("an unavailable device section is treated like an unknown one", () => {
    expect(openDeviceSection("audio", bare)).toBeNull();
    expect(openDeviceSection("backup", bare)).toBeNull();
    expect(openDeviceSection("diagnostics", bare)).toBe("diagnostics");
  });

  test("schema, connection, legacy, unknown and no section are not device sections", () => {
    expect(openDeviceSection("vu", full)).toBeNull();
    expect(openDeviceSection("connection", full)).toBeNull();
    expect(openDeviceSection("system", full)).toBeNull();
    expect(openDeviceSection("info", full)).toBeNull();
    expect(openDeviceSection("nope", full)).toBeNull();
    expect(openDeviceSection(null, full)).toBeNull();
  });
});

describe("systemSummaryText", () => {
  const facts = { timezone: true, wifi: true };

  test("prefers the wifi network", () => {
    expect(systemSummaryText(facts, "HomeNet", "Europe/Berlin")).toBe("HomeNet");
  });

  test("falls back to the timezone while the network is unknown or absent", () => {
    expect(systemSummaryText(facts, "", "Europe/Berlin")).toBe("Europe/Berlin");
    expect(systemSummaryText({ ...facts, wifi: false }, "HomeNet", "Europe/Berlin")).toBe(
      "Europe/Berlin",
    );
  });

  test("is empty when neither is known or the capability is missing", () => {
    expect(systemSummaryText(facts, "", null)).toBe("");
    expect(systemSummaryText({ ...facts, timezone: false }, "", "Europe/Berlin")).toBe("");
  });
});
