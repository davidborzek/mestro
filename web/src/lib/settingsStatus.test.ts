import { describe, expect, test } from "bun:test";
import { statusLine, type StatusContext, type StatusKey } from "./settingsStatus";

const TEXTS: Record<StatusKey, string> = {
  "status.inlineVu": "{kind} meter",
  "status.vuSkins": "{count} skins",
  "status.vuFirst": "{skin} first",
  "status.standby": "standby {value} %",
  "status.seconds": "{value} s",
  "status.backup": "Back up and restore",
  "status.diagnostics": "For bug reports",
};

// choices render as "<last key segment>:<value>" so the tests see
// which key each line reads
function context(
  values: Record<string, unknown>,
  over: Partial<StatusContext> = {},
): StatusContext {
  return {
    value: (key) => values[key],
    choice: (key) => (values[key] === undefined ? "" : `${String(values[key])}`),
    skin: (skin) => skin.charAt(0).toUpperCase() + skin.slice(1),
    t: (key, vars) =>
      Object.entries(vars ?? {}).reduce((text, [k, v]) => text.replace(`{${k}}`, v), TEXTS[key]),
    decimal: (value) => String(value).replace(".", ","),
    maSummary: "Connected · Living room",
    audioOutput: "Schiit Modi 3",
    networkSummary: "HomeNet",
    version: "0.1.0",
    ...over,
  };
}

describe("statusLine", () => {
  test("now playing: the layout and the inline meter, none when it is off", () => {
    const on = context(
      { "now-playing.layout": "Side", "now-playing.inline-vu": "led" },
      {
        choice: (key) =>
          ({ "now-playing.layout": "Side", "now-playing.inline-vu": "LED" })[key] ?? "",
      },
    );
    expect(statusLine("now-playing", on)).toBe("Side · LED meter");
    const off = context({ "now-playing.layout": "side", "now-playing.inline-vu": "off" });
    expect(statusLine("now-playing", off)).toBe("side");
  });

  test("vu: the skin count and the first skin of the cycle", () => {
    const c = context({ "vu.cycle": ["night", "cream", "round"] });
    expect(statusLine("vu", c)).toBe("3 skins · Night first");
    expect(statusLine("vu", context({ "vu.cycle": [] }))).toBe("");
    expect(statusLine("vu", context({}))).toBe("");
  });

  test("display: brightness and standby brightness, whichever is known", () => {
    expect(
      statusLine(
        "display",
        context({ "display.brightness": 100, "display.standby-brightness": 0 }),
      ),
    ).toBe("100 % · standby 0 %");
    expect(statusLine("display", context({ "display.standby-brightness": 20 }))).toBe(
      "standby 20 %",
    );
    expect(statusLine("display", context({}))).toBe("");
  });

  test("pop-ups: the toast position and the duration in seconds", () => {
    const c = context({ "osd.position": "Bottom", "osd.toast-duration": 2000 });
    expect(statusLine("notifications", c)).toBe("Bottom · 2 s");
    expect(
      statusLine("notifications", context({ "osd.position": "Top", "osd.toast-duration": 1500 })),
    ).toBe("Top · 1,5 s");
  });

  test("design, home and standby read their choices", () => {
    expect(
      statusLine("theme", context({ "theme.palette": "Amber", "theme.variant": "Tonal" })),
    ).toBe("Amber · Tonal");
    expect(statusLine("home", context({ "hub.layout": "Cards" }))).toBe("Cards");
    expect(
      statusLine(
        "standby",
        context({ "clock.style": "Digital", "clock.background.source": "Cover" }),
      ),
    ).toBe("Digital · Cover");
  });

  test("the hand-built sections come from the device facts", () => {
    const c = context({});
    expect(statusLine("connection", c)).toBe("Connected · Living room");
    expect(statusLine("audio", c)).toBe("Schiit Modi 3");
    expect(statusLine("network", c)).toBe("HomeNet");
    expect(statusLine("backup", c)).toBe("Back up and restore");
    expect(statusLine("update", c)).toBe("0.1.0");
    expect(statusLine("diagnostics", c)).toBe("For bug reports");
    expect(statusLine("reset", c)).toBe("");
  });

  test("an unknown section has no line", () => {
    expect(statusLine("from-the-future", context({}))).toBe("");
  });
});
