# Building the image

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

Neither target re-runs a package that is already built, so a local
`output/` keeps two things a defconfig or board edit should change:
changed package options (util-linux's `partx`, say) and the boot
splash, which psplash copies only when it unpacks its source. After
such an edit, clean that package first:
`image/scripts/enter.sh make util-linux-dirclean psplash-dirclean`.
CI builds from scratch and never hits this.

## The Buildroot pin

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

## How the player binary builds

`mestro` is a regular Buildroot cargo package
(`image/package/mestro`): the source is the repository itself
(local site method), Buildroot compiles it with its own Rust
toolchain (a newer rustc than the dev shells — check CI warnings
on bumps) and links it against the sysroot it just built. The
crate set is vendored into the build tree at package-extract time
(same as Buildroot's own cargo packages; the crate cache lives on
the /cache volume). The kiosk features are pinned in the package:
`linuxkms,ota,rpi,wifi-setup,audio-output,timezone,ssh`.

The fonts ship as their own packages (`image/package/font-inter`,
`font-material-symbols`), pinned upstream and hash-checked,
installing exactly the two files `board/mestro/common/fonts.conf`
lists.

## Quick tests on a running kiosk

Skip the image:
`nix develop .#pi -c cargo build --profile pi -p mestro --no-default-features --features linuxkms,ota,rpi,wifi-setup,audio-output,timezone,ssh`
links against the container-built toolchain in `output/host`
(build the image once first) and produces a binary for the exact
libs the image ships — swap `/usr/bin/mestro` live (the root is a
writable overlay; the swap is gone after a reboot).
