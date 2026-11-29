# mestro kiosk image

A flash-and-go SD image for Raspberry Pi 4 (aarch64): mestro on
the DRM plane (linuxkms, GPU-accelerated via vc4/v3d + Skia GL),
squeezelite with the VISEXPORT shm ring for the VU meters, and a
system that runs entirely from RAM — piCorePlayer-style.

## Layout

| Partition | Type | Content |
|---|---|---|
| 1 (boot) | FAT32, 512 MiB | the system in two slots `Image.a`/`Image.b` (kernel with embedded initramfs), DTBs, firmware, `config.txt` |
| 2 (data) | FAT32 `MESTRODATA`, 32 MiB in the image, the rest of the card after the first boot (the `GROW-DATA` request, see [First boot](#first-boot-the-data-partition-grows)) | `wpa_supplicant.conf` (written by the setup hotspot), mestro state/config (settings, the env files mestro writes) — survives reflashes, editable on Windows/macOS |

The image file is about 545 MiB raw; the unused space compresses
away, so the `.img.xz` stays small. The boot partition has room for
two growing kernel slots. Cards flashed from an older image keep
their 256 MiB boot partition (the layout only changes on a flash);
the update's free-space check, see [Upgrades](#upgrades), protects
them.

### Flashing

Write the decompressed `.img` to the card with Etcher, Raspberry Pi
Imager ("Use custom") or `dd`. Without any of them, python3 and its
standard library are enough (Windows, macOS, Linux). **Double-check
the device path: this overwrites the whole device, and writing to
the wrong one destroys its data.** Unmount the card's partitions
first and run it with the rights to write the raw device (root /
administrator):

Save this as `flash.py`:

```python
import lzma, os, sys

image_path, device = sys.argv[1], sys.argv[2]
with lzma.open(image_path) as image, open(device, "r+b", buffering=0) as card:
    while chunk := image.read(4 << 20):
        card.write(chunk)
    card.flush()
    os.fsync(card.fileno())
```

and run it as `python3 flash.py mestro-<version>-pi4.img.xz <device>`
(`python` on Windows).

- Linux: `/dev/sdX` or `/dev/mmcblkN` (`lsblk` lists them)
- macOS: `/dev/rdiskN` (the raw device; `diskutil list` shows N,
  `diskutil unmountDisk /dev/diskN` first)
- Windows: `\\.\PhysicalDriveN` (`N` from Disk Management), in an
  elevated prompt

Wait for the script to return: it flushes what it wrote
(`os.fsync`), but the operating system may still hold the card's
other state, so eject the card safely (`udisksctl power-off`,
"Eject" in the file manager, "Safely Remove Hardware") before
pulling it.

### First boot: the data partition grows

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
    see [Sound card / HAT](#sound-card--hat). Never edit that file; mestro
    overwrites it. (The env files and the restart command are build-time
    settings: CONTRIBUTING.md, "Building for another image")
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

## Build

Everything builds inside one container — locally with podman, in
CI with docker, the same image (`image/Dockerfile`): a pinned
Buildroot submodule plus a BR2_EXTERNAL tree (this `image/`
directory) that owns the defconfig, the packages and the board
files. Nothing on the host is needed beyond the container runtime
and git (for the submodule); in particular the image build never
touches nix — the dev shells stay for the player itself.

```sh
git clone <mestro> && cd mestro
image/scripts/enter.sh make mestro_pi4
# → output/images/mestro.img
```

`enter.sh` builds the container, inits the `buildroot/` submodule
if needed, and runs the command with the repo mounted at `/build`
and the cache volume at `/cache`, as the calling user. Build from
a regular clone: in a `git worktree` the `.git` file points
outside the mount, so the image's version string loses its git
hash. With no
command it opens a shell in the container — that is where
`make menuconfig`, `make clean` and the Buildroot targets below
belong.

The cache volume (default `~/.cache/pi/mestro-cache`, override
with `MESTRO_CACHE_DIR`) holds everything that survives
`make clean`:

| dir | content |
|---|---|
| `dl/` | the Buildroot download cache, incl. the cargo crate cache (`dl/br-cargo-home`) |
| `cc/` | ccache |
| `bun/` | the bun package cache (the web app build) |

The build output (`output/`, gitignored) stays in the tree —
`make clean` keeps its `host/` toolchain, so only the target
packages rebuild. A first build with an empty cache needs network
(cargo fetches the crate set once); afterwards everything,
including `make clean` cycles, runs offline.

The root `Makefile` is the entry point:

| command | effect |
|---|---|
| `make mestro_pi4` | defconfig + build the image from an empty target dir (see below) |
| `make mestro_pi4-fast` | the same, keeping `output/target` — incremental |
| `make mestro_pi4-config` | only (re)write `output/.config` |
| `make web` | rebuild `web/dist` (the mestro crate embeds it) |
| `make <buildroot target>` | falls through to Buildroot (`clean`, `menuconfig`, `mestro-dirclean`, `show-info`, …) |

Both rebuild the mestro package first (`mestro-rebuild`):
a local-source package is rsynced into the build tree once, so
without that step the image would keep the sources of the previous
build. The rsync excludes `buildroot/`, `output/`, `target/` and
`web/node_modules` — `web/dist` is included on purpose.

Buildroot never removes a file that a package or the overlay no
longer installs, so an incremental build keeps stale files in the
image (a deleted init script, say). `make mestro_pi4` therefore
starts from an empty `output/target` and drops the packages' install
stamps: nothing is recompiled, every package installs again into the
fresh target — what CI's clean build gives. `-fast` skips that for
a quick edit-and-flash loop; use the plain target before an image
you ship.

### The Buildroot pin

`buildroot/` is a git submodule pinned to a stable tag
(2026.08.x). Buildroot releases quarterly; a regular series gets
bugfix releases until the next one, the February release of every
odd year is an LTS series with three years of bugfix and security
releases. We ride the current stable line and settle on the next
LTS (2027.02.x, spring 2027), following its point releases.

The pin defines the whole package set, toolchain included: the
image ships what the tag ships, not what Buildroot `master` has.
2026.08.x comes with the Bootlin 2025.08-1 toolchain (glibc 2.41)
— extensions with prebuilt binaries must not need a newer glibc
(python-build-standalone and static Go/Rust tools don't). Bumps are **manual** — commit the new
gitlink, never let automation touch it (Renovate does not manage
submodules) — and one bump = one PR that rebuilds the image and
re-checks the package versions (`make show-info`) plus the rootfs
file list against the previous build.

### How the player binary builds

`mestro` is a regular Buildroot cargo package
(`image/package/mestro`): the source is the repository itself
(local site method), Buildroot compiles it with its own Rust
toolchain (a newer rustc than the dev shells — check CI warnings
on bumps) and links it against the sysroot it just built. The
crate set is vendored into the build tree at package-extract time
(same as Buildroot's own cargo packages; the crate cache lives on
the /cache volume). The kiosk features are pinned in the package:
`linuxkms,ota,rpi,wifi-setup,audio-output,timezone`.

The fonts ship as their own packages (`image/package/font-inter`,
`font-material-symbols`), pinned upstream and hash-checked,
installing exactly the two files `board/mestro/common/fonts.conf`
lists.

### Quick tests on a running kiosk

Skip the image: `nix develop .#pi -c cargo build --profile pi`
links against the container-built toolchain in `output/host`
(build the image once first) and produces a binary for the exact
libs the image ships — swap `/usr/bin/mestro` live (the root is a
writable overlay; the swap is gone after a reboot).

## Extensions (tcz)

The kiosk boots through `kinit` (the initramfs `/init`, which the
kernel runs by default): the initramfs
root is combined with every extension into one live root via
overlayfs (piCore's package model — see kinit in the rootfs
overlay). An extension is a squashfs image of a complete file
tree; installing one is a file copy:

```sh
scp my-thing.tcz root@<pi>:/data/tce/
ssh root@<pi> mestro-reboot   # active after the next boot
```

Loading order: name order; `/data/tce/onboot.lst` (one filename
per line, `#` comments) limits the selection. Earlier extensions
shadow later ones; the base system always loses against an
extension (leftmost layer wins).

Building a tcz needs any Linux box with `squashfs-tools`:

```sh
mksquashfs <dir> my-thing.tcz -comp xz -noappend
```

Three sourcing recipes, pick by situation:

| Source | Recipe |
|---|---|
| Buildroot package (`BR2_PACKAGE_*`) | `make <pkg>` in a copy of the buildroot tree with the same defconfig, extract the package's files from `output/target`, mksquashfs — exact toolchain match |
| Prebuilt standalone tarball (python-build-standalone, Go tools, …) | unpack, mksquashfs — binaries built against older glibc run against the image's glibc 2.41 |
| Your own files | arrange a directory tree as it should appear under /, mksquashfs |

Everything on `/data` survives re-flashes and OTA upgrades — the
upgrade only swaps the kernel image, never the data partition.

## Upgrades

From the web app: Settings → Info → System update, pick the
`Image` file. The upload streams straight into the inactive slot.

Over SSH — opt-in and key-only. No key ships in the image, root
has no password, there is no console login, and dropbear refuses
passwords (`-s`). To enable it, put your public key at
`authorized_keys` on the `MESTRODATA` partition (FAT, editable from
any PC, before or after the first boot); it becomes
`/root/.ssh/authorized_keys` at boot (`S02data`). Without that file
the daemon does not start and port 22 stays closed
(`S50dropbear`). The host keys live on the data partition too, so
`known_hosts` survives upgrades.

**Free space:** before the new slot file is written, the update
checks that the image fits on the boot partition (`statvfs`): the
image size (the upload's `Content-Length`, or the file's size for
`mestro-update install <file>`) plus 1 MiB for FAT clusters and the
trial file, minus the old file in the target slot, which is replaced.
If it does not fit the update stops before anything is touched — the
web answers `507 Insufficient Storage` (docs/remote.md), the CLI
prints the needed and free MiB and exits 1. A stream from stdin
(`install -`) has no length up front: it is checked while writing,
and a partition that runs full removes the partial slot file and
fails the same way. The running slot is never in play. Cards with the
old 256 MiB boot partition (two kernel slots of about 80 MB plus
firmware) fit today's images; the check turns a too-big future image
into a clear refusal instead of a half-written slot.

The whole system is one file — the rootfs lives in the initramfs
embedded in the kernel image. The boot partition holds two of them,
`Image.a` and `Image.b`; `kernel=` in `config.txt` names the
running one. An upgrade writes the other slot and boots it once on
trial, no re-flashing. The upgrade itself is Rust —
`/usr/sbin/mestro-update` (`crates/mestro-update`, the Raspberry Pi
firmware's config.txt/tryboot.txt A/B scheme behind a boot-control
trait; it checks the boot partition's free space first — see below); `/usr/sbin/mestro-upgrade` and `mestro-reboot` stay as thin
wrappers with the old flags (SSH habits). One updater at a time,
across processes: the CLI, the web OTA and the trial guard
serialize on a lock at `/run/mestro-update.lock`. An
install never waits for the lock — the second caller is told an
update runs (the web answers 409); commit and abandon wait a
bounded 30 s instead of failing, so an upload that just finished
cannot make the trial's commit miss. Installs are also refused while
this boot is an undecided trial — a new upload would delete the
tryboot.txt its own decision still needs. That refusal runs under
the lock, after the boot store is mounted, so no install can be
underway during an undecided trial: the commit's wait only ever
bridges another decision, not a running upload.

```sh
# stream it from the build machine (nothing is buffered in RAM)
cat output/images/Image | \
	ssh root@<pi> "mestro-update install --reboot - $(sha256sum output/images/Image | cut -d' ' -f1)"
```

The trial uses the firmware's one-shot `tryboot`: that boot reads
`tryboot.txt` (a copy of `config.txt` pointing at the new slot)
and starts with the SoC watchdog armed. `S04trial` starts
`mestro-update trial` right after the data partition is mounted —
one process that takes the watchdog over (a slow boot can't trip
it), feeds it until three minutes after boot, and checks the new
image every five seconds: mestro has to run stably, the device
has to be on a network (an address and a default route on wlan0 or
eth0, or the setup hotspot), and mestro's web endpoint has to
answer. It retries until two minutes after boot, then commits —
`config.txt` switches to the new slot and the watchdog turns off
again. On a normal boot the same command just drops a trial that
never committed. Anything else goes back to the previous slot on
its own:

| the new image … | what happens |
|---|---|
| runs, on the network, web endpoint answers | committed (usually within a minute) |
| boots, mestro crashes | the trial guard reboots → previous slot |
| no network or no web endpoint 2 min after boot | the trial guard reboots → previous slot |
| hangs before userspace (kernel, early init) | the watchdog resets after 60 s → previous slot |
| hangs later, no decision 3 min after boot | the guard stops feeding, the watchdog resets → previous slot |
| power cut during the trial | next boot reads `config.txt` → previous slot |

Every trial leaves its logs on the data partition in
`/data/state/mestro/trial-boot/` (`summary.txt` with the result,
`ota.log`, `mestro.log`, `dmesg.txt`; snapshotted every ten
seconds while the trial runs, so a trial that dies still leaves
them), overwritten by the next trial — a rolled-back upgrade can
still be diagnosed (over SSH, from the SD card, or in the
diagnostics download, which includes them).

`mestro-update status` shows the running and a pending slot.
Without `--reboot` the trial starts at the next
`mestro-update reboot --tryboot`; plain `mestro-update reboot`
(never busybox `reboot`, it hangs the initramfs kiosk) stays on the
current slot. Like a shutdown, the reboot first sends SIGTERM (then
SIGKILL) to every other process until `/data` can be remounted
read-only (that marks the FAT clean; a plain unmount would only drop
the inner of its two mounts, kinit's outer one stays), then unmounts
`/boot`. A card that is already marked dirty stays so until a
`fsck.fat`: Linux never clears an existing dirty flag.

## WiFi setup (hotspot)

mestro owns the radio (feature `wifi-setup`, `crates/mestro-os/src/wifi/`):
without a usable `wpa_supplicant.conf` — or after 60 s without a
route on a configured player — it runs wpa_supplicant in AP mode
as the open hotspot `mestro-XXXX` (last four hex digits of the
MAC) on `10.42.0.1/24`, with dnsmasq for DHCP, a wildcard DNS
(every name resolves to the player, `mestro.setup` included) and
the RFC 8910 captive-portal option. Phones open the setup page by
themselves — the web endpoint runs on port 80 in the image
(`MESTRO_REMOTE_PORT=80` in S50mestro), so `mestro.setup` and the
portal URI carry no port. A fallback hotspot retries the saved
network every two minutes (never while a phone is connected to
it); a hotspot that cannot start falls back to the last working
network. The addresses are configurable in `[wifi]`
(docs/configuration.md).

The image ships `regulatory.db` (wireless-regdb) — without it the
kernel stays on the passive world regdom `00` and 5 GHz stays
restricted. mestro switches wifi power save off by default
(brcmfmac's default on state costs ~300 ms latency spikes and
stream reconnects) and re-applies it after every association. A
country pins the regdom via the config file
`/data/config/mestro/config.toml` (the data FAT — editable on any
OS):

```toml
[wifi]
power-save = false
# country = "DE"
```

## Sound card / HAT

squeezelite plays on a `hw:` ALSA device, bit-perfect. mestro owns its
config: it writes `/data/state/mestro/squeezelite.env` (`OUTPUT`, `NAME`,
`SERVER`, `EXTRA`) from the audio settings (Settings → Audio, or `[audio]`
in the config file); an empty setting falls back to what mestro derives,
and squeezelite restarts once when the file changes. Nothing on the data
partition to edit. The details:
[configuration.md](../docs/configuration.md#audio).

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
  image ships `dtparam=audio=off` (no headphone jack card); remove
  that line to get the Pi's jack back, then choose it under
  Settings → Audio.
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

## Bug reports (diagnostics)

The web app's Settings → Info → *Download diagnostics* saves one
JSON file (`GET /diagnostics`, paired phones only): the version,
the redacted settings, the wifi status, the tail of `/tmp/mestro.log`
(and `.old`, the previous run) and `/tmp/ota.log`, the last trial
boot's copies from `/data/state/mestro/trial-boot/`, `/proc/version`,
`/proc/asound/cards` and the output of `mestro-update status`.
Tokens, the pairing PIN and wifi passphrases are removed; host
keys, `wpa_supplicant.conf` and the settings overlay are never read.
The log locations are build settings (`MESTRO_LOG_DIR`,
`MESTRO_STATUS_COMMAND`, CONTRIBUTING.md). The live logs are in
RAM: take the report before a reboot to keep the crash it is
about. A rolled-back upgrade survives in the trial-boot copies.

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
