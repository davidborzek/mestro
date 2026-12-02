# Sound output

- **A USB DAC works out of the box.** Plug it in before the
  player starts and the music plays through it.
- **A HAT** — a sound card that sits on the Pi's pins — needs one
  extra line in the player's boot settings, and a restart. It is
  the line your HAT's manual calls its *device-tree overlay*;
  the file lives on the SD card and opens in any editor on any
  computer. Step by step:
  [audio and the player](../development/audio-output.md).
- The Pi's **headphone jack** and **HDMI audio** are off by default,
  because they sound noticeably worse than a DAC. To use them
  anyway: open `config.txt` on the SD card in any editor, delete the
  line `dtparam=audio=off`, start the player again and choose the
  output under *Settings → Audio*.

## Picking the output

On your phone: *Settings → Audio → Audio output*. It lists every
sound device the player found; the active one is marked.
Choosing one restarts the player's audio — if the new output
can't be opened, the previous one stays active.

A DAC plugged in while the player is already running is not
picked up by itself: choose it under *Settings → Audio* on the
phone, or restart the player.
