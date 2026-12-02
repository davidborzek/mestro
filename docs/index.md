# mestro

**A touchscreen network player for Music Assistant**

mestro turns a Raspberry Pi and a touch panel into a player for
[Music Assistant](https://music-assistant.io/): the screen shows
what plays — the cover art, the track, a VU meter, the queue and
your library — and you control it right there or from your phone.

No browser, no desktop, nothing to click through: the player
starts in seconds and shows only what it needs to. It ships as a
ready image for the Raspberry Pi 4, and the whole setup runs from
your phone.

<div class="grid screens" markdown>

<figure markdown>
![Now playing](screenshots/now-playing.png)
<figcaption>Now playing</figcaption>
</figure>

<figure markdown>
![Home screen](screenshots/hub.png)
<figcaption>The home screen</figcaption>
</figure>

<figure markdown>
![Standby clock](screenshots/standby.png)
<figcaption>Standby</figcaption>
</figure>

</div>

## What you need

- a **Raspberry Pi 4**;
- a **screen**: the official Raspberry Pi 7" touch display or a
  compatible 5"/7" DSI panel (an HDMI screen works too);
- **sound**: a USB DAC or a sound-card HAT that sits on the Pi's
  pins, for good sound;
- an **SD card**, any size from 1 GB up;
- [Music Assistant](https://music-assistant.io/) running
  somewhere on your network.

[Get started](get-started/index.md){ .md-button .md-button--primary }

## How it works, in order

1. [What you need](get-started/what-you-need.md) — the parts
   that make a player.
2. [Put mestro on an SD card](get-started/put-mestro-on-the-sd-card.md) — write the image with the standard tools.
3. [Set up your player](get-started/set-up-your-player.md) — the phone flow: WiFi, pairing, Music Assistant.
4. [Install the app on your phone](get-started/install-the-app-on-your-phone.md) — Add to Home Screen on Android and iPhone.

From there, everything is on the screen or in the phone app.

## Where to go

- [Get started](get-started/index.md) — from a bag of parts to a working player.
- [Using mestro](using/index.md) — playing music, the VU meters, standby, updates.
- [Help](help/index.md) — troubleshooting, bug reports, starting over.
- [Development](development/index.md) — file formats, protocols and internals, for tinkerers and contributors.

## What you get

<div class="grid cards" markdown>

- **Now playing**

    ---

    The cover art over its own blurred backdrop, the track, a
    seekable progress bar, transport buttons and volume — with an
    optional line about the stream's quality.

    [Playing music →](using/playing-music.md)

- **VU meters**

    ---

    Analog dials, a spectrum analyzer, an LED strip — pick the
    ones you like, or draw your own.

    [The VU meters →](using/the-vu-meters.md)

- **Queue and library**

    ---

    Browse artists, albums and playlists, search with the
    on-screen keyboard, play, add to the queue.

    [Playing music →](using/playing-music.md)

- **Standby**

    ---

    Turn it off and the screen becomes a dim clock — over black,
    the last cover, or a slideshow of your pictures.

    [Standby and the clock →](using/standby-and-the-clock.md)

- **Set up from your phone**

    ---

    The player opens its own WiFi hotspot on the first boot. No
    keyboard, no editing files on the SD card.

    [Set up your player →](get-started/set-up-your-player.md)

- **The phone app**

    ---

    An installable app for what the screen doesn't cover: power,
    the display, every setting, system updates.

    [Install the app →](get-started/install-the-app-on-your-phone.md)

- **Remote control**

    ---

    USB remotes and keyboards work out of the box, and there is a
    Home Assistant integration.

    [Remote control →](using/remote-control.md)

- **Colors from the cover**

    ---

    The whole look can take its accent color from the artwork,
    or stay in a warm amber.

    [The screen →](using/the-screen.md)

</div>

!!! note "Status: alpha"

    Daily use on one setup (Pi 4 with a 5" DSI panel). Expect
    rough edges, and please report them — see
    [Report a problem](help/report-a-problem.md).
