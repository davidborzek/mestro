# Troubleshooting

## The screen stays black

- **Give it a minute on the very first boot.** The player
  prepares the SD card before anything shows.
- Check the **display cable** — the flat ribbon between the Pi
  and the panel — and the **power supply**.
- Was the **power pulled during the very first boot**? The card
  can be left half-prepared: the player comes up without its
  storage for settings and WiFi and opens its hotspot again, but
  nothing you set up is kept. Re-flash the card ([Put mestro on
  an SD card](../get-started/put-mestro-on-the-sd-card.md)) and
  set it up again.

## No sound

- On your phone, check *Settings → Audio output*: which
  output is active?
- A **DAC plugged in while the player was running** is not
  picked up by itself — choose it under *Settings → Audio output*, or
  restart the player.
- The **headphone jack and HDMI** are never used — only USB DACs
  and HATs. A **HAT** needs its one boot-settings line: see
  [Sound output](../using/sound-output.md).

## Can't find the hotspot

- The hotspot only opens when the player has **no WiFi yet**
  (first boot) or has **lost its network**. A player that is
  happily on your network doesn't open one — use the phone app
  or the address on the screen.
- It is named `mestro-XXXX`, the same four letters as on the
  player's screen.

## The phone can't reach the player

- The phone has to be **on the same network** — or, during
  setup, on the player's hotspot.
- During setup: if your phone drops off the hotspot while
  joining your WiFi, **the join probably worked**. Reconnect
  the phone to your WiFi and scan the new QR code on the screen.
- Type the **address shown on the player's screen** into the
  browser; during setup that is `mestro.setup`.

## “Player … is unavailable in Music Assistant”

- Music Assistant lists the player but cannot reach it. The
  player picks the entry that is really there when **several
  players share the same name** (for example after a
  network change); if it still shows this, the one it picked
  is offline.
- Open Music Assistant and check *Settings → Players*. Delete the
  stale entries with the same name — mestro never deletes
  players for you.

## An update failed

- **Wrong file?** The update needs the `.Image` file from the
  release, not the `.img.xz` (that one flashes a fresh card).
- **"Does not fit"**: the player refused it before changing
  anything — your current version stays.
- **The player didn't come back**: give it a few minutes. The
  new version runs on trial; if it misbehaves, the player
  reboots onto the previous version by itself.
- Still failing? Re-flash the card with the new version:
  [Put mestro on an SD card](../get-started/put-mestro-on-the-sd-card.md).

## It lost WiFi

The player opens its hotspot again by itself and keeps retrying
your WiFi every two minutes. Two ways out:

- join the hotspot `mestro-XXXX` and pick a different network in
  the setup page, or
- from the phone app: *Settings → Network & time → Change network* — and
  then move your phone to the new network, or the app can't
  reach the player anymore.

Keep in mind: when the player changes networks, your phone has
to be on the new one for the app to reach it again.
