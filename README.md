<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-dark.svg">
    <img src="docs/brand/logo-light.svg" alt="mestro" width="320">
  </picture>
</h1>

<p align="center">
  <strong>A touchscreen network player for Music Assistant</strong>
</p>

<p align="center">
  <a href="https://github.com/davidborzek/mestro/actions/workflows/ci.yml"><img src="https://github.com/davidborzek/mestro/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/davidborzek/mestro" alt="License: GPL-3.0-or-later"></a>
  <a href="https://github.com/davidborzek/mestro/releases"><img src="https://img.shields.io/github/v/release/davidborzek/mestro?include_prereleases&sort=semver" alt="Release"></a>
</p>

<p align="center">
  <a href="https://davidborzek.github.io/mestro/">Documentation</a> ·
  <a href="https://github.com/davidborzek/mestro/releases">Releases</a>
</p>

<p align="center">
  <img src="docs/screenshots/now-playing.png" width="32%" alt="Now playing">
  <img src="docs/screenshots/hub.png" width="32%" alt="Home screen">
  <img src="docs/screenshots/standby.png" width="32%" alt="Standby clock">
</p>

Build your own network player: a Raspberry Pi, a touch panel and a
DAC, with [Music Assistant](https://music-assistant.io/) as the
brain. mestro shows and controls whatever plays — cover art, the
track, a VU meter, the queue and your library.

mestro is a native Rust/[Slint](https://slint.dev) app that draws
straight to the display: no browser, no desktop, boots in seconds.
It ships as a ready-to-flash image for the Raspberry Pi 4 and runs
on any Linux desktop for trying it out.

> [!NOTE]
> **Status: alpha.** Daily use on one setup (Pi 4 with a 5" DSI
> panel). Expect rough edges, and please report them.

## Quick start

1. Flash the image to an SD card and boot.
2. Join the hotspot `mestro-XXXX` with your phone and pick your WiFi.
3. Scan the new QR code on the screen, sign in to Music Assistant and
   pick the player.

Everything else — hardware, configuration, VU skins, the web app, the
image, development — is in the
[documentation](https://davidborzek.github.io/mestro/). The Markdown
sources live in [`docs/`](docs/index.md); contributors start at
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

mestro is free software under the
[GNU General Public License v3.0 or later](LICENSE).

It is built on [Slint](https://slint.dev), used under Slint's
GPLv3 option — which is what allows mestro to run on dedicated
devices like the player image at no cost.
