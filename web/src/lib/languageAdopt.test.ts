import { describe, expect, test } from "bun:test";
import { createLanguageAdopter, deviceLanguageOf, type AdoptSend } from "./languageAdopt";
import type { StateData } from "./protocol";

const stateWith = (ui: Record<string, unknown> | undefined): StateData =>
  ({
    config: {},
    effective: ui === undefined ? {} : { ui },
    overrides: [],
    base_path: null,
    provider_status: "",
    remote_url: "",
  }) as StateData;

describe("the device language of a settings state", () => {
  test("reads effective ui.language", () => {
    expect(deviceLanguageOf(stateWith({ language: "de" }))).toBe("de");
  });

  test("is English when the tree lacks it or the value is unknown", () => {
    expect(deviceLanguageOf(stateWith({ language: "en" }))).toBe("en");
    expect(deviceLanguageOf(stateWith({ language: "fr" }))).toBe("en");
    expect(deviceLanguageOf(stateWith({}))).toBe("en");
    expect(deviceLanguageOf(stateWith(undefined))).toBe("en");
  });
});

describe("the setup wizard's language adoption", () => {
  test("offers the phone's language through the atomic adopt op", async () => {
    const offers: { key: string; value: unknown }[] = [];
    const send: AdoptSend = {
      adoptSetting: async (key, value) => {
        offers.push({ key, value });
      },
    };
    await createLanguageAdopter(send, () => "de")();
    expect(offers).toEqual([{ key: "ui.language", value: "de" }]);
  });

  test("offers once per page load, a failure retries later", async () => {
    let fail = true;
    const offers: { key: string; value: unknown }[] = [];
    const send: AdoptSend = {
      adoptSetting: async (key, value) => {
        if (fail) throw new Error("not paired yet");
        offers.push({ key, value });
      },
    };
    const adopt = createLanguageAdopter(send, () => "en");
    await adopt();
    expect(offers).toEqual([]);
    fail = false;
    await adopt();
    expect(offers).toEqual([{ key: "ui.language", value: "en" }]);
    await adopt();
    expect(offers).toEqual([{ key: "ui.language", value: "en" }]);
  });
});
