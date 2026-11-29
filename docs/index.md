# mestro

**A touchscreen network player for Music Assistant**

[Get started](get-started/index.md){ .md-button .md-button--primary }
[View on GitHub](https://github.com/davidborzek/mestro){ .md-button }

<p align="center">
  <img src="screenshots/now-playing.png" width="32%" alt="Now playing">
  <img src="screenshots/hub.png" width="32%" alt="Home screen">
  <img src="screenshots/standby.png" width="32%" alt="Standby clock">
</p>

Build your own network player: a Raspberry Pi, a touch panel and a
DAC, with [Music Assistant](https://music-assistant.io/) as the
brain. mestro shows and controls whatever plays — cover art, the
track, a VU meter, the queue and your library.

mestro is a native Rust/[Slint](https://slint.dev) app that draws
straight to the display: no browser, no desktop, boots in seconds.
It ships as a ready-to-flash image for the Raspberry Pi 4 and runs
on any Linux desktop for trying it out.

!!! note "Status: alpha"

    Daily use on one setup (Pi 4 with a 5" DSI
    panel). Expect rough edges, and please report them.

<div class="grid cards" markdown>

- **Now playing**

    ---

    Cover art over its own blurred backdrop, stream quality, seekable
    progress, transport and volume.

    [Now playing →](using/now-playing.md)

- **VU meters**

    ---

    Analog faceplates, a spectrum analyzer, an inline LED meter — fed from
    squeezelite.

    [VU meters →](using/vu-meters.md)

- **Queue and library**

    ---

    Browse, search with an on-screen keyboard, play, add to the queue.

    [Queue and library →](using/queue-and-library.md)

- **Standby**

    ---

    A dim clock over black, the cover or a slideshow of your pictures.

    [Standby →](using/standby.md)

- **Set up from your phone**

    ---

    The player opens its own WiFi hotspot on first boot. No SSH, no editing
    files on the SD card.

    [First setup →](get-started/first-setup.md)

- **Companion web app**

    ---

    An installable app for what Music Assistant doesn't cover: power, views,
    VU skin, backlight, every device setting, system updates.

    [The web app →](using/web-app.md)

- **Remote control**

    ---

    USB remotes and keyboards, `mestro ctl`, and a WebSocket channel on the
    LAN.

    [Remote control →](using/remote-control.md)

- **Robust config**

    ---

    A broken setting is skipped and reported, never a black screen.

    [Configuration →](configuration/index.md)

- **Customization**

    ---

    Custom VU faceplates are a manifest plus SVG art; standby faces are one
    Slint file.

    [VU skins →](customization/vu-skins.md) ·
    [Standby faces →](customization/standby-faces.md)

</div>

## Features

- **Now playing** — cover art over its own blurred backdrop,
  title/artist/album, stream quality (codec, sample rate, bit
  depth), seekable progress, transport, volume. Two layouts: cover
  beside the text, or the cover edge to edge.
- **Accent from the cover** — the whole UI can take its accent
  color from the artwork, or stay in a warm amber.
- **VU meters** — analog faceplates, a spectrum analyzer, an inline
  LED meter; fed from squeezelite. Custom faceplates are a manifest
  plus SVG art ([VU skins](customization/vu-skins.md)).
- **Queue and library** — browse, search with an on-screen
  keyboard, play, add to the queue.
- **Standby** — a dim clock (digital, analog or your own face) over
  black, the cover or a slideshow of your pictures
  ([standby faces](customization/standby-faces.md)). Dims the backlight.
- **Set up from your phone** — on first boot the player opens its own
  WiFi hotspot; join it and pick your network. Then scan the QR code,
  sign in to Music Assistant and pick the player. No SSH, no editing
  files on the SD card.
- **Companion web app** — an installable app (add it to your home
  screen) for what Music Assistant doesn't cover: the player's power,
  what the display shows, the VU skin, the backlight, every device
  setting, system updates ([web protocol](development/remote-protocol.md)).
- **Remote control** — USB remotes and keyboards, `mestro ctl`, and a
  WebSocket channel on the LAN.
- **Robust config** — a broken setting is skipped and reported,
  never a black screen.
