# Flash the image

## Flashing

Download `mestro-<version>-pi4.img.xz` from the
[releases](https://github.com/davidborzek/mestro/releases) and write
it to an SD card (8 GB or more). Both tools below take the `.img.xz`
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

## First boot: the data partition grows

The image's data partition is 32 MiB and holds an empty file
`GROW-DATA` in its root: the request to take the whole card. On every
boot, `/usr/libexec/mestro/grow-data` (shell, called by `kinit` and
by `S02data` right before they mount the partition, exit status
ignored) extends p2 to the end of the card — and only when that
file is there. A card without it is never written, whatever it
holds.

**A card flashed from an older image does not grow by itself.** To
grow it on purpose: copy an empty file named `GROW-DATA` (exactly
that, no extension) to the data partition (`MESTRODATA`, it shows up
on any PC) and reboot the player.

1. it only acts when `GROW-DATA` is on p2, p2 is the last partition
   of a dos table, more than 64 MiB of the card follow it, p2 is not
   mounted and holds at most 8 MiB — a fresh flash, with the wifi
   template and whatever a headless setup put there before the
   first boot (`wpa_supplicant.conf`, `authorized_keys`,
   `mestro.env`, `timezone`). Anything else is left alone, so every
   later boot skips it;
2. it copies the files to RAM and verifies the copy;
3. `sfdisk` extends p2 (type 0xC kept), `partx -u` makes the kernel
   see it without a reboot;
4. `mkfs.vfat -F 32 -n MESTRODATA` creates the new filesystem (FAT
   cannot be grown in place with the tools on the image) and the
   files are copied back and compared — all but `GROW-DATA`: the
   request is consumed by a successful grow and never copied back.

On a refusal (more than 8 MiB, a missing tool, …) and on a failure
the file stays, so a later boot tries again once the cause is gone.
What happened goes to the kernel log (`dmesg | grep grow-data`).
The boot partition is never written.

If a step fails (not a power cut) the old table is put back and
p2's start and size are read back from sysfs; only when they match
the original is a filesystem made again and the files copied back.
If the table does not come back, or a `umount` fails, nothing more
is written and nothing is deleted: the files stay in RAM in
`/tmp/grow-data.*/stash`, and the kernel log names the path (`kinit`'s
`/tmp` is the initramfs root, which stays readable after boot at
the same path; for `S02data` it is the chroot's `/tmp`). The files
are removed only once they are verified on the card.

A power cut between steps 3 and 4 — a window of seconds — leaves p2
without a valid filesystem: the player still boots (it only needs
p1), but runs without `/data` — the setup hotspot comes up,
settings and wifi are not kept. Re-flash the card, or create the
filesystem again from another machine (`mkfs.vfat -F 32 -n
MESTRODATA` on p2) and set up again. Before step 3 nothing on the
card has changed.
