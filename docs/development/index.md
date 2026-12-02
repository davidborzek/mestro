# Development

The technical half of the docs: file formats, protocols and
internals. If you just want the player to work, start at
[Get started](../get-started/index.md); when a user page says
"details", it lands here.

- [Configuration file](configuration.md) — every setting as a file: all keys, their defaults, precedence.
- [Audio and the player](audio-output.md) — how the output is picked: USB DACs, HATs, what the player writes for the audio engine.
- [The image](image/index.md) — partitions, updates in depth, the WiFi hotspot, SSH, extensions, logs.
- [Custom VU skins](vu-skins.md) — a manifest plus SVG art, or a full Slint skin.
- [Custom standby faces](standby-faces.md) — a clock face is one Slint file.
- [Remote protocol](remote-protocol.md) — the web endpoint: configuration, auth model, frames.
- [Keys and commands](remote-control.md) — the keyboard map, its defaults, and the command line.
- [The web app in depth](web-app-install.md) — installing on a phone, the pairing cookie, HTTPS limits.
- [The setup wizard](setup-wizard.md) — the first-run flow as the web app runs it.
- Behind the settings: [Now Playing](now-playing-config.md) · [the VU cycle](vu-cycle.md) · [the standby background](standby-background.md)
- [Architecture](architecture.md) — the crates and the staged path to a workspace.
- [Contributing](contributing.md) — layout, dev setup, checks, protocol notes.
- [Building the image](building-the-image.md) — the container, the make targets, the Buildroot pin.
- [Try it on a desktop](try-it-on-a-desktop.md) — run it without a Pi.
- [Brand](../brand/README.md) — the mark, the wordmark, the colours.

Under the hood mestro is a native Rust app with a
[Slint](https://slint.dev) UI that draws straight to the
display: no browser, no desktop, boots in seconds. The sound
comes from squeezelite talking to Music Assistant over the
network.
