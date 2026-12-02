# Troubleshooting and logs

## Boot messages

The panel stays black from power-on until the boot splash: the
kernel console runs on `tty3` (the panel shows `tty1`), with `quiet
loglevel=3`, no kernel logo (`logo.nologo`) and no cursor
(`vt.global_cursor_default=0`). Nothing is lost, it only doesn't
reach the screen:

- `dmesg` over [SSH](ssh.md) shows the kernel log of the running boot.
- After an update, the trial boot keeps a copy in
  `/data/state/mestro/trial-boot/dmesg.txt`.
- A serial cable on the GPIO header (`ttyAMA0`, 115200 baud) always
  shows everything.

To see the messages on the panel again, edit `cmdline.txt` on the
boot partition (FAT, readable on any computer): change
`console=tty3` back to `console=tty1` and remove `quiet loglevel=3`
and `logo.nologo`. An OTA update leaves this file alone.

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
`MESTRO_STATUS_COMMAND`, [contributing](../development/contributing.md#building-for-another-image)). The live logs are in
RAM: take the report before a reboot to keep the crash it is
about. A rolled-back upgrade survives in the trial-boot copies.
