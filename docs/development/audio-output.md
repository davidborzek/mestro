# Sound card / HAT

squeezelite plays on a `hw:` ALSA device, bit-perfect. mestro owns its
config: it writes `/data/state/mestro/squeezelite.env` (`OUTPUT`, `NAME`,
`SERVER`, `EXTRA`) from the audio settings (Settings → Audio, or `[audio]`
in the config file); an empty setting falls back to what mestro derives,
and squeezelite restarts once when the file changes. Nothing on the data
partition to edit. The details:
[configuration](configuration.md#audio).

mestro picks the output at startup (feature `audio-output`):

- **USB DACs work out of the box**: plug it in before the boot, mestro
  derives `OUTPUT=hw:CARD=<id>` and restarts squeezelite once. Several
  cards: a USB DAC beats an I2S HAT; among equals the lower card
  number. A DAC that enumerates slowly gets ~10 s before mestro
  decides.
- **HATs (I2S) need their device-tree overlay**: edit `config.txt` on
  the boot partition (FAT, any OS) and add the overlay of your board
  — `dtoverlay=hifiberry-dacplus`, `hifiberry-digi`,
  `iqaudio-dacplus` or `allo-boss-dac-pcm512x-audio` (the full list
  is the `overlays/` folder next to it; its kernel driver must be in
  the image — the four above are). Reboot. The card appears as a
  sound card, and mestro picks it. The
  image ships `dtparam=audio=off` (no headphone jack card, the
  Pi's analog output is noisy); remove that line to get the jack
  back, then choose it under Settings → Audio. HDMI audio appears
  with the KMS driver either way.
- The built-in headphone jack and the HDMI ports are never picked
  automatically — with only those present `OUTPUT` stays empty and
  squeezelite uses its own default (mestro logs a warning).
- To use another card: Settings → Audio → Audio output (it sets the
  `audio.output` setting). A DAC plugged in **later** is not picked up by
  itself (no hotplug); choose it there, or reboot.

`NAME` becomes `mestro-XXXX` (the hotspot's suffix, from the wifi
MAC) and `SERVER` the host of the Music Assistant url — this also
finds MA in another subnet, where the broadcast discovery cannot.
To pin your own, set `audio.name` / `audio.server` (Settings → Audio).
