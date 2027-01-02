# Updates (OTA, A/B, trial boot)

From the web app: Settings → About → System update, pick the
`Image` file **and its `.minisig` signature**. The upload streams
straight into the inactive slot.



**Free space:** before the new slot file is written, the update
checks that the image fits on the boot partition (`statvfs`): the
image size (the upload's `Content-Length`, or the file's size for
`mestro-update install <file>`) plus 1 MiB for FAT clusters and the
trial file, minus the old file in the target slot, which is replaced.
If it does not fit the update stops before anything is touched — the
web answers `507 Insufficient Storage` ([web protocol](../remote-protocol.md)), the CLI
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
# stream it from the build machine (nothing is buffered in RAM).
# The image needs its signature: copy the .minisig over first (for a
# release download it from the release page), a local build with
# MESTRO_OTA_ALLOW_UNSIGNED=1 installs without one
scp mestro-<version>-pi4.Image.minisig root@<pi>:/tmp/ && \
	cat output/images/Image | \
		ssh root@<pi> "mestro-update install --reboot - --signature /tmp/mestro-<version>-pi4.Image.minisig $(sha256sum output/images/Image | cut -d' ' -f1)"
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

## Signed updates

Every image a player installs is signed. The format is minisign's
prehashed Ed25519 ("ED"): the `.minisig` file carries a signature
over the BLAKE2b-512 of the image and, separately, a signature over
that signature plus the *trusted comment* — which names the image's
version and target board, `mestro <version> pi4`. Anyone can verify
a release with the stock tool:

```sh
minisign -Vm mestro-<version>-pi4.Image -p release.pub
```

**How it is enforced:** the image streams into the slot exactly as
before, and the signature's prehash is fed in the same loop as the
sha256 — nothing extra is read back, nothing buffered. The verdict
lands *before* the trial boot is armed: a failed check removes the
new slot file and changes nothing else (the web answers `422`, the
CLI prints the reason). Two checks run: the image signature against
the embedded keyring, and the trusted comment against the board the
updater runs on — a properly signed image for another board is
refused too. A legacy non-prehashed (`Ed`) signature is refused with
its own message.

**The keys** live in `crates/mestro-update/keys/` (see its
`README.md` — the key ids, and that the secrets are the
repository's Actions secrets) and are embedded at build time: `release.pub` signs
the releases, `reserve.pub` is the rotation key — trusted from day
one, so a rotation is just "sign with the reserve now, drop
`release.pub` from the directory once no installed player should
accept it". The secret halves are GitHub Actions secrets
(`MESTRO_SIGNING_KEY`, `MESTRO_SIGNING_PASSWORD` — a password
without quotes or backslashes; minisign reads it only from a
terminal, so the workflow drives one) and exist nowhere
else; the release workflow signs `dist/mestro-*-pi4.Image` with
`-t "mestro <version> pi4"` (version = the tag without the `v`)
and then *verifies against the committed `crates/mestro-update/keys/release.pub` in the
same job* — a secret key and a committed public key that diverged
fail the release. Branch and PR builds never sign; their images
stay unsigned dev artifacts.

**How a signature reaches the install:**

- over SSH, `mestro-update install <Image> --signature <Image.minisig>`
  — or the `<Image>.minisig` next to the image is picked up on its
  own
- over the web app, the `.minisig`'s whole text rides base64 in the
  `X-Signature` request header of `POST /ota` (it is ~300 bytes —
  no multipart). The upload is parsed *before* the image streams:
  a missing, malformed or untrusted signature answers before
  anything is written ([web protocol](../remote-protocol.md))

**What the signature does not cover yet:** it proves an image
came from this project and names its board, but not that it is
newer — a validly signed older release installs too (the trial
boot and rollback still apply). A monotonic number in the signed
comment, refused when lower than the running one, is the planned
next step (Android's rollback index is the model; among embedded
peers only Android/ChromeOS enforce this on the device).

**Self-built images** are unsigned, and a build refuses them by
default. Set `MESTRO_OTA_ALLOW_UNSIGNED=1` at build time to install
them anyway — the one escape hatch, and only in your own build:

```sh
MESTRO_OTA_ALLOW_UNSIGNED=1 cargo build -p mestro --features ota,rpi …
```

To sign your own images with your own key instead, put your
`*.pub` in a directory and build with `MESTRO_OTA_KEYS=/path/to/it`
(both are build settings,
[configuration](../configuration.md)); then sign with the matching
secret key (minisign 2.x generates an Ed25519 key with `-E` — its
default is the newer SLH-DSA, which this updater does not read):

```sh
minisign -G -E -p my.pub -s my.key
minisign -S -s my.key -m my-pi4.Image -t "mestro 0.0.0-dev pi4"
```
