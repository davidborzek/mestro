import { describe, expect, test } from "bun:test";
import { APP_NAME, pageTitle } from "./pageTitle";

describe("pageTitle", () => {
  test("names the page and the player", () => {
    expect(pageTitle({ page: "Settings", player: "Living Room" })).toBe("Settings · Living Room");
  });

  test("drops an empty part", () => {
    expect(pageTitle({ page: "Remote", player: "" })).toBe("Remote");
    expect(pageTitle({ page: "", player: "Kitchen" })).toBe("Kitchen");
  });

  test("falls back to the app name", () => {
    expect(pageTitle({ page: " ", player: "" })).toBe(APP_NAME);
  });
});
