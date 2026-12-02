# Updating mestro

Updates install from your phone — no re-flashing, and nothing
you set up is lost: your settings, WiFi and pictures stay as
they are.

1. Download the update file from the
   [releases page](https://github.com/davidborzek/mestro/releases):
   the one named `mestro-<version>-pi4.Image`. Not the
   `.img.xz` — that one is for flashing a fresh card.
2. On your phone: *Settings → About → System update*.
3. Pick the file and tap *Upload and install*. Keep the window
   open and the player powered.
4. The player installs the update and restarts. Then it **tests**
   the new version: it has to come up, join the network and
   answer. That takes a few minutes — the window tells you when
   it's done.

**If something is wrong, the player goes back by itself.** The
new version runs on trial; when it doesn't come up properly, the
player reboots onto the previous version without you doing
anything. The screen keeps working either way.

If the player refuses the file — it doesn't fit on the card,
say — nothing is changed and your current version stays.

How the update really works (the trial boot, the free-space
check, updating over SSH): [updates in
depth](../development/image/updates.md).
