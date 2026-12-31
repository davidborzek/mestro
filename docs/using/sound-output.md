# Sound output

- **A USB DAC works out of the box.** Plug it in before the
  player starts and the music plays through it.
- **A HAT** — a sound card that sits on the Pi's pins — needs one
  extra line in the player's boot settings, and a restart. It is
  the line your HAT's manual calls its *device-tree overlay*;
  the file lives on the SD card and opens in any editor on any
  computer. Step by step:
  [audio and the player](../development/audio-output.md).
- **HDMI** works too: plug the Pi into a receiver or TV and the
  music goes there, digital and lossless.
- The Pi's **headphone jack** works as well, good enough for a
  small speaker; a DAC sounds clearly better.

With several outputs connected, mestro takes them in this order:
USB DAC, HAT, HDMI (only a port with something plugged in), the
headphone jack. You can always pick another one yourself.

## Picking the output

On your phone: *Settings → Sound → Output*. It lists every
sound device the player found; the active one is marked.
Choosing one restarts the player's audio — if the new output
can't be opened, the previous one stays active.

A DAC plugged in while the player is already running is not
picked up by itself: choose it under *Settings → Sound → Output* on the
phone, or restart the player.
