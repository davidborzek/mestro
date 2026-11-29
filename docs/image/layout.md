# Layout and partitions

| Partition | Type | Content |
|---|---|---|
| 1 (boot) | FAT32, 512 MiB | the system in two slots `Image.a`/`Image.b` (kernel with embedded initramfs), DTBs, firmware, `config.txt` |
| 2 (data) | FAT32 `MESTRODATA`, 32 MiB in the image, the rest of the card after the first boot (the `GROW-DATA` request, see [First boot](../get-started/flash-the-image.md#first-boot-the-data-partition-grows)) | `wpa_supplicant.conf` (written by the setup hotspot), mestro state/config (settings, the env files mestro writes) — survives reflashes, editable on Windows/macOS |

The image file is about 545 MiB raw; the unused space compresses
away, so the `.img.xz` stays small. The boot partition has room for
two growing kernel slots. Cards flashed from an older image keep
their 256 MiB boot partition (the layout only changes on a flash);
the update's free-space check, see [Updates](updates.md), protects
them.

## What the system looks like

- No root partition: the rootfs is an initramfs inside the kernel
  image. The SD card is only read at boot; zero wear afterwards.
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
    see [Sound card / HAT](../configuration/audio-output.md). Never edit that file; mestro
    overwrites it. (The env files and the restart command are build-time
    settings: [Building for another image](../development/contributing.md#building-for-another-image))
  - `/data/state/mestro/mestro.env` — written by mestro (`TZ`, from the
    timezone setting; the image bakes `/etc/localtime` = Europe/Berlin,
    `TZ` overrides it). Settings → System → Time zone writes it and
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
