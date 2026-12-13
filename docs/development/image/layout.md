# Layout and partitions

| Partition | Type | Content |
|---|---|---|
| 1 (boot) | FAT32, 512 MiB | the system in two slots `Image.a`/`Image.b` (kernel with embedded initramfs), DTBs, firmware, `config.txt` |
| 2 (data) | FAT32 `MESTRODATA`, 32 MiB in the image, the rest of the card after the first boot (the `GROW-DATA` request, see [First boot](#first-boot-the-data-partition-grows)) | `wpa_supplicant.conf` (written by the setup hotspot), mestro state/config (settings, the env files mestro writes) — survives OTA updates (re-flashing the card writes a fresh one: [back it up first](../../help/back-up-and-restore.md)), editable on Windows/macOS |

The image file is about 545 MiB raw; the unused space compresses
away, so the `.img.xz` stays small. The boot partition has room for
two growing kernel slots. Cards flashed from an older image keep
their 256 MiB boot partition (the layout only changes on a flash);
the update's free-space check, see [Updates](updates.md), protects
them.

## What the system looks like

- No root partition: the rootfs is an initramfs inside the kernel
  image, so the system runs from RAM. The card is written only by
  settings changes and updates.
- **No mestro config file, no CLI flags**: the service runs bare
  `mestro` — the linuxkms backend picks the connector's preferred
  DRM mode itself (`SLINT_DRM_MODE` overrides). First boot shows
  the setup hotspot's WiFi QR (no network yet) or the pairing QR;
  the phone + the settings UI write everything into `/data`; a plain
  flash seeds nothing but the wifi template
  - `wpa_supplicant.conf` — written by mestro when you pick a
    network on the setup page (a hand-written one works too;
    `/etc/mestro-defaults/wpa_supplicant.conf` is the template).
    mestro keeps the last working one as `wpa_supplicant.conf.good`
  - **no `squeezelite.env` here**: mestro owns squeezelite's config. It
    writes `/data/state/mestro/squeezelite.env` from the `audio.*`
    settings (Settings → Audio; `[audio]` in `config.toml`, incl. `extra`
    for further flags) and restarts squeezelite when the content changes —
    see [Sound card / HAT](../audio-output.md). Never edit that file; mestro
    overwrites it. (The env files and the restart command are build-time
    settings: [Building for another image](../contributing.md#building-for-another-image))
  - `/data/state/mestro/mestro.env` — written by mestro (`TZ`, from the
    timezone setting; the image bakes `/etc/localtime` = Europe/Berlin,
    `TZ` overrides it). Settings → Network & time → Time zone writes it and
    restarts mestro to apply it — feature `timezone`; the first paired
    browser's zone is adopted once, later phones never change it. The
    legacy `/data/timezone` file (read by `S02data` into `/etc/localtime`)
    still works underneath; `TZ` wins
  - `/data/mestro.env` — **yours**, the expert escape hatch: environment
    for mestro, sourced by `S50mestro` after mestro's own file
    (`RUST_LOG`, `SLINT_DRM_OUTPUT`, `SLINT_DRM_MODE`, …; a `TZ` here wins).
    Optional, never created or written by mestro; CRLF and a UTF-8 BOM
    from Windows editors are handled
- Squeezelite: the **upstream Buildroot package** with
  `BR2_PACKAGE_SQUEEZELITE_VISEXPORT` (the shm ring mestro's VU
  reads, crates/mestro/src/vu/mod.rs) and **no resampler**: `hw:` output stays
  bit-perfect.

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
