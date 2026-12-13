# mestro brand

<p>
  <img src="logo-dark.svg" alt="mestro logo on dark" width="320">
  &nbsp;
  <img src="icon.svg" alt="app icon" width="72">
</p>

The mark is a play triangle sending out two waves: a player that
gets its music over the network. The wordmark is Comfortaa Bold,
outlined as paths.

## Files

| File | Use |
|---|---|
| `logo-dark.svg` | lockup for dark backgrounds (README dark mode, the boot screen) |
| `logo-light.svg` | lockup for light backgrounds |
| `mark.svg`, `mark-light.svg` | the mark alone, on dark / on light |
| `mark-small.svg` | the simplified mark for 32 px and below (one wave) |
| `icon.svg` | app icon (rounded tile) → `web/public/icons/icon-*.png` |
| `icon-maskable.svg` | maskable PWA icon, full bleed → `maskable-512.png`, `apple-touch-icon.png` |
| `favicon.svg` | browser tab icon → `web/public/icons/favicon.svg` |
| `splash.svg` | the 800×480 boot splash → `image/board/mestro/rpi4/splash.png` |

The SVGs here are the source. The shipped PNGs are exported from
them (`rsvg-convert`; the splash flattened to an opaque 8-bit RGB PNG
for psplash), and `crates/mestro/ui/brand/logo.svg` is a copy of
`logo-dark.svg` for the boot screen.

## Colours

| | |
|---|---|
| Amber `#f3bd6e` | mark and wordmark on dark |
| Amber rim `#a8783c` | the outer wave on dark |
| Ink `#14120f` | ground (same as the app's `Theme.bg`) |
| Deep amber `#9a6420`, rim `#c08a45` | the mark on light |
| `#3a2c1c` | the wordmark on light |

No transparency in the mark: the device renderer blends
semi-transparent images wrong, so the outer wave is a solid tone.

## Font licence

The wordmark is drawn from **Comfortaa** by Johan Aakerlund,
© The Comfortaa Project Authors (<https://github.com/alexeiva/comfortaa>),
licensed under the [SIL Open Font License 1.1](https://openfontlicense.org)
with the Reserved Font Name "Comfortaa". The logo uses the outlines
as artwork; no Comfortaa font file ships with mestro.

The web app's text is set in **Inter** (variable, Latin subset) by
The Inter Project Authors (<https://github.com/rsms/inter>), also under
the SIL Open Font License 1.1. The font file ships with the web app
(`web/src/assets/fonts/inter-latin.woff2`), the licence text sits next
to it (`OFL.txt`).
