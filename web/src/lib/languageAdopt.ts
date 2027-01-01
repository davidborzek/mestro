// the setup wizard's language adoption: the phone offers its own
// language, the player takes it only while ui.language was never
// set (neither the config file nor a settings write) — mirroring
// the timezone adopt. The server's `adopt` op decides, atomically:
// a choice made on the panel in the meantime is never overridden.
// DOM-free so bun test drives it.

import type { StateData } from "./protocol";

export type AdoptSend = {
  adoptSetting: (key: string, value: unknown) => Promise<unknown>;
};

// the phone's own language, mapped to the player's vocabulary
export function browserLanguage(): "de" | "en" {
  return navigator.language.toLowerCase().startsWith("de") ? "de" : "en";
}

// the device's language in a settings state (ui.language, "en" when
// missing or unknown) — the one place the web app derives it
export function deviceLanguageOf(state: StateData): "de" | "en" {
  const ui = (state.effective.ui ?? {}) as Record<string, unknown>;
  return ui.language === "de" ? "de" : "en";
}

export function createLanguageAdopter(
  send: AdoptSend,
  language: () => "de" | "en" = browserLanguage,
): () => Promise<void> {
  let done = false;
  return async () => {
    if (done) return;
    try {
      await send.adoptSetting("ui.language", language());
      done = true;
    } catch {
      // not paired yet or the socket dropped — the next wizard
      // visit offers again
    }
  };
}
