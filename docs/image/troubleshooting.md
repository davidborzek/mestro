# Troubleshooting and logs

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
