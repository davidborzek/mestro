# The image

A flash-and-go SD image for Raspberry Pi 4 (aarch64): mestro on
the DRM plane (linuxkms, GPU-accelerated via vc4/v3d + Skia GL),
squeezelite with the VISEXPORT shm ring for the VU meters, and a
system that runs entirely from RAM — piCorePlayer-style.

This section covers the image as it runs on the player. Flashing it and
the first boot are in [Get started](../../get-started/put-mestro-on-the-sd-card.md);
building it yourself is in [Building the image](../building-the-image.md).

- [Hardware](hardware.md) — the board, the panel, where settings live
- [Layout and partitions](layout.md) — the two partitions, what lives on /data
- [Updates](updates.md) — OTA, the A/B slots, the trial boot
- [WiFi setup (hotspot)](wifi-setup.md)
- [SSH access](ssh.md)
- [Extensions (tcz)](extensions.md)
- [Sound card / HAT](../audio-output.md)
- [Troubleshooting and logs](troubleshooting.md)

## Known limits

- Raspberry Pi 4 only (Pi 3/5 and Zero 2 W defconfigs are
  follow-ups).
- The backlight at 0 % is dim, not fully off.
- The panel's touch firmware can hang the display bus under heavy
  backlight traffic; mestro routes backlight writes through the
  firmware mailbox to avoid it.

## Follow-up backlog

- settings UI: `[window] scale` picker (needs the app restart
  flow — SLINT_SCALE_FACTOR is read at backend init)
- USB-C gadget network as a rescue path
- release pipeline: versioned images + checksums as release assets
