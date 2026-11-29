# Hardware

The image boots straight into mestro (Buildroot, runs from RAM,
about 80 MB). Your settings, WiFi and pictures live on a small FAT
partition you can edit from any computer.

**Hardware:** Raspberry Pi 4 with a DSI touch panel (the official
7" display or a compatible 5"/7" panel). Audio out through
squeezelite to a USB DAC (works out of the box) or an I2S HAT
(one `dtoverlay` line, see [Sound card / HAT](../configuration/audio-output.md)).

Next: [flash the image](flash-the-image.md).
