# What you need

## The parts

- **A Raspberry Pi 4.** The image is built for the Pi 4; other
  models are not supported yet.
- **A screen**: the official Raspberry Pi 7" touch display, or a
  compatible 5"/7" DSI panel, is what mestro is built and tested
  for; touch and brightness work out of the box. An HDMI screen
  shows mestro too: touch works if the screen has USB touch, and
  its brightness is set on the screen itself.
- **Sound**, any of these: a USB DAC (a small box between the Pi
  and your amp), a sound-card HAT on the Pi's pins (one extra
  setting), HDMI into a receiver or TV (digital, lossless), or the
  Pi's headphone jack. See [Sound output](../using/sound-output.md).
- **An SD card**, any size from 1 GB up: mestro runs from memory
  and barely uses the card.
- **Power** for the Pi (its own supply) and for the screen, if it
  needs one.

## Music Assistant

mestro is a player for
[Music Assistant](https://music-assistant.io/) — the screen shows
and controls whatever Music Assistant plays on it. Music
Assistant has to run somewhere on your network: on a server, a
NAS, or in Home Assistant. If you don't have it yet, set it up
first and connect at least one music source (a streaming service
or your own files) — then come back here.

!!! note "One player per screen"

    Every mestro screen is one Music Assistant player. Want
    music in two rooms? Two players, two SD cards.

Next: [put mestro on an SD card](put-mestro-on-the-sd-card.md).
