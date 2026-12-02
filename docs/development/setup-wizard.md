# The setup wizard

1. Flash the image to an SD card and boot ([Put mestro on an SD card](../get-started/put-mestro-on-the-sd-card.md)).
2. The screen shows a WiFi QR code: join the hotspot `mestro-XXXX`
   with your phone. The setup page opens by itself (otherwise open
   `mestro.setup` in the browser) — pick your network and enter its
   password.
3. Back on your home WiFi, scan the new QR code on the screen, sign
   in to Music Assistant and pick the player.

On first boot the player opens its own WiFi hotspot; join it and pick your
network. Then scan the QR code, sign in to Music Assistant and pick the
player. No SSH, no editing files on the SD card.

If the player later loses its network, it opens the hotspot again
and keeps retrying the saved network every two minutes.

The hotspot in detail: [WiFi setup (hotspot)](image/wifi-setup.md).

## The setup wizard

The wizard's steps, as the web app runs them:

`intro → url (probe) → login (skipped for schema < 28) → player →
done`. Login persists `music-assistant.url` + `token`; the player
step persists `url` + `player`. Connection changes **rewire the
live provider session** (`SourceCommand::Reconnect`) — no app
restart is needed; the done screen polls until the provider
reports connected. The wizard takes over the app on an
unconfigured player; afterwards the remote tab is the default.

While `music-assistant.url` is empty the player shows the first-run
overlay (QR code + wizard URL) until a verified connection exists.

## Updates

**Updates** install from the web app (Settings → About → System
update) or over SSH, without re-flashing. Each update boots once on
trial and falls back to the previous version by itself if it does
not come up. Building the image yourself and adding extensions:
[Building the image](building-the-image.md) and
[Extensions](image/extensions.md); how updates work:
[Updates](image/updates.md).
