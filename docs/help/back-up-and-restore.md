# Back up and restore

A backup is one file with everything your player needs to come
back: settings, the Music Assistant connection, Wi-Fi, SSH keys.
Worth grabbing before a re-flash or an SD-card swap — a fresh
card starts from zero, and the backup puts it all back.

## Download a backup

*Settings → System → Backup* on the phone app. The player suggests
a password — keep it somewhere safe, the backup cannot be opened
without it. You can type your own; the suggestion (four short
groups of letters and digits, like `K7QM2-…`) is simply a strong
one. The download then asks for nothing else.

Two things to decide:

- **Without a password**: possible, but the file then holds your
  Music Assistant token, your Wi-Fi password and your SSH keys
  readable by anyone who gets the file — and pairing is not
  included without a password. The app shows the same warning
  before it lets you.
- **Include extensions**: the checkbox starts checked, so
  extras you installed yourself come along. They can be large —
  if the player refuses because the file would be too big,
  uncheck it and re-install them the same way you did before.

With a password the file can be opened on any computer with the
`age` tool — mestro does not lock you in.

## Restore a backup

Pick the file in the same section. The player checks it
completely first and shows you what it found — when it was made,
which mestro version, and how many files are in it. Only when you
confirm does anything change:

- the files in the backup go back onto the player;
- files that are on the player but not in the backup stay;
- the player restarts, and comes back with your settings, your
  Music Assistant connection and your Wi-Fi. Paired phones that
  were paired back then work again — the pairing came along.

A wrong password or a damaged file changes nothing: the player
says so and leaves everything as it is.

## When to make one

- before writing a new image onto the card;
- whenever you installed extensions or SSH keys and want a
  safety net;
- every now and then, so it is recent when you need it.

Keep the file and the password together somewhere the player is
not — a cloud note, a USB stick, your computer. The backup is
encrypted, but it is still every secret the player holds.
