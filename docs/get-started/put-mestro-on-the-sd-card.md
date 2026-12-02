# Put mestro on an SD card

Download `mestro-<version>-pi4.img.xz` from the
[releases page](https://github.com/davidborzek/mestro/releases) and write
it to an SD card (any size from 1 GB up). Both tools below take the `.img.xz`
as it is, no need to unpack it first.

=== "Raspberry Pi Imager"

    The easiest way, on Windows, macOS and Linux:
    [raspberrypi.com/software](https://www.raspberrypi.com/software/).

    1. *Choose Device*: Raspberry Pi 4.
    2. *Choose OS*: scroll down to **Use Custom** and pick the
       downloaded `.img.xz`.
    3. *Choose Storage*: the SD card.
    4. When it asks about OS customisation, choose **No**: mestro sets
       itself up from your phone on the first boot.
    5. *Write*, then wait for the verification to finish.

=== "balenaEtcher"

    [etcher.balena.io](https://etcher.balena.io/), on Windows, macOS
    and Linux: *Flash from file* → the `.img.xz`, *Select target* →
    the SD card, *Flash!*. Etcher checks the written card afterwards.

=== "dd (Linux, macOS)"

    Find the card first, and double-check it: `dd` overwrites
    whatever device you name.

    - Linux: `lsblk` shows it as `/dev/sdX` or `/dev/mmcblkN`.
    - macOS: `diskutil list` shows it as `/dev/diskN`; unmount it with
      `diskutil unmountDisk /dev/diskN` and write to the raw device
      `/dev/rdiskN`.

    ```sh
    xzcat mestro-<version>-pi4.img.xz | sudo dd of=/dev/sdX bs=4M conv=fsync status=progress
    ```

    On macOS use `bs=4m` and drop `status=progress` if your `dd` does
    not know it.

Eject the card safely before pulling it, then put it into the Pi and
power it on.

## First boot

The first boot takes a moment to prepare the card, then the screen
shows a WiFi QR code and the setup moves to your phone:
[Set up your player](set-up-your-player.md). What exactly the
player does to the card on that first boot:
[the image, in detail](../development/image/layout.md#first-boot-the-data-partition-grows).

!!! tip "Do not pull the power on the first boot"

    The one moment the card is being worked on is the first boot,
    right at the start. If the power dies there, re-flash the card —
    see [the screen stays black](../help/troubleshooting.md#the-screen-stays-black).
