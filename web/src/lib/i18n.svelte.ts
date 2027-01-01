// tiny i18n for the app: two locales, no framework. The string
// tables live in strings.generated.ts — one shared catalogue
// (i18n/de.po at the repository root) holds them together with the
// panel's translations; `bun run gen:i18n` regenerates the module.
//
// The locale resolves in this order: the per-browser override
// (localStorage `mestro.locale`), the device's ui.language setting
// (once connected), the browser language.

import { appStrings, schemaStrings } from "./strings.generated";

export type Locale = "de" | "en";
export type Key = keyof typeof appStrings.de;

// the per-browser override: "de"/"en" = this browser always speaks it,
// absent = follow the player. Kept across visits.
const LOCALE_KEY = "mestro.locale";

function browserLocale(): Locale {
  return navigator.language.toLowerCase().startsWith("de") ? "de" : "en";
}

function savedOverride(): Locale | null {
  if (typeof localStorage === "undefined") return null;
  const saved = localStorage.getItem(LOCALE_KEY);
  return saved === "de" || saved === "en" ? saved : null;
}

// module-level runes: every component imports these directly, no
// prop drilling (works in *.svelte.ts, runes mode). State lives in
// one object — Svelte forbids reassigning an exported $state. The
// override mirrors localStorage so rows can react to its change;
// `device` is the last language the player reported ("" = not
// connected yet).
const state = $state({
  locale: savedOverride() ?? browserLocale(),
  override: savedOverride(),
  device: "" as Locale | "",
});
// a forced locale (the mock's ?lang= for screenshots) also beats
// the device's language on the handshake
let forced = false;

// forced > browser override > device language (when known) > browser
function resolveLocale(): Locale {
  return state.override ?? (state.device || browserLocale());
}

export function getLocale(): Locale {
  return state.locale;
}

// `remember`: the user's own pick is kept for the next visit; a
// forced locale (the mock's ?lang= for screenshots) is not — and
// stays active instead of following the player
export function setLocale(next: Locale, remember = true) {
  state.locale = next;
  forced = !remember;
  if (!remember) return;
  try {
    localStorage.setItem(LOCALE_KEY, next);
  } catch {
    // private mode: the pick lasts for this visit only
  }
}

// the device's language (ui.language: always de or en once
// connected), applied whenever the settings state is (re)read: a browser without its own
// override follows the player (a forced locale keeps its pick).
// Never persisted — it is the device's fact, not this browser's choice.
export function applyDeviceLanguage(language: Locale) {
  state.device = language;
  if (forced) return;
  state.locale = resolveLocale();
}

// the per-browser override row ("App language in this browser"):
// null = like the player
export function browserOverride(): Locale | null {
  return state.override;
}

export function setBrowserOverride(next: Locale | null) {
  state.override = next;
  if (next === null) {
    try {
      localStorage.removeItem(LOCALE_KEY);
    } catch {
      // private mode: nothing was stored anyway
    }
    if (!forced) state.locale = resolveLocale();
    return;
  }
  setLocale(next);
}

export function t(key: Key, vars?: Record<string, string>): string {
  let text: string = appStrings[state.locale][key] ?? appStrings.en[key] ?? key;
  for (const [name, value] of Object.entries(vars ?? {})) {
    text = text.replace(`{${name}}`, value);
  }
  return text;
}

// schema-driven strings. The device serves English labels; the
// catalogue overrides them per key — `settings.<key>` for a field
// label, `settings.section.<id>`, `settings.option.<value>`. Keys
// without an entry keep the schema's own text (the fallback).
export function tf(key: string, fallback: string): string {
  const table = schemaStrings[state.locale] as Record<string, string>;
  return table[key] ?? fallback;
}
