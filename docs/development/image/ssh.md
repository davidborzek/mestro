# SSH in depth

The user side — adding a key, switching it on: [SSH access](../../using/ssh-access.md).
This page is how it works on the device.

SSH is opt-in and key-only. No key ships in the image, root has
no password, there is no console login, and dropbear refuses
passwords (`-s`). There are two ways to switch it on:

- **From the phone app**: Settings → Device → Advanced → SSH.
  The first key switches it on; the switch turns the daemon off
  and on.
  The card needs the `ssh` build feature (on by default in the
  image) and pairing — a paired phone is already effectively root.
- **By hand**: put your public key at `authorized_keys` on the
  `MESTRODATA` partition (FAT, editable from any PC, before or
  after the first boot).

Both edit the same file — `/data/authorized_keys` is the one
source of truth. The web app validates what it accepts (type
allow-list, the blob's embedded type must match, no options or
control characters) and deduplicates by key. Lines it cannot parse
(hand-written options, for example) are never touched or
rewritten, and the app reports how many are there.

What the parts do:

- **S02data** copies `/data/authorized_keys` to
  `/root/.ssh/authorized_keys` (dir 0700, file 0600) at boot. The
  web app mirrors every change there at once — dropbear reads the
  file per login, so a new key applies without a restart.
- **S50dropbear** starts only when a key exists, and never while
  the off marker exists. Without a key the daemon does not start
  and port 22 stays closed.
- **The off marker** `/data/state/mestro/ssh-off` is the switch:
  the web app's *SSH enabled* toggle writes and removes it
  (`mestro_os::ssh::OFF_MARKER`, a build setting — the init
  scripts name the same literal). Off keeps the keys; on needs at
  least one key, and removing the last key while SSH is on stops
  the daemon again. Adding a key while SSH is on starts the daemon
  when it is not running (a fresh device, or after the last key
  went) — the same rule the image applies at boot.

mestro starts and stops dropbear through `/etc/init.d/S50dropbear`
with `start`/`stop` (also a build setting, `MESTRO_SSH_CTL`).
Everything it writes goes through the atomic-write discipline
(tmp file in the same directory, fsync, rename).

The host keys live on the data partition too
(`/data/dropbear`, linked to `/etc/dropbear`), so `known_hosts`
survives upgrades. The off marker and the keys ride in every
backup, so a restore brings the switch and the keys back.
