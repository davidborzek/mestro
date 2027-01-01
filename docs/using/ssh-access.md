# SSH access

SSH lets you log into the player from a computer: to look at logs,
or to fix something by hand. It is off until you add a key, and it
never takes a password — only the keys you add.

## Switch it on

On your phone: *Settings → Device → Advanced → SSH*.

1. Paste your public key into the field and tap *Add*. It is the
   one-line text in a file like `~/.ssh/id_ed25519.pub` on your
   computer (starting with `ssh-ed25519` or `ssh-rsa`). No key
   yet? `ssh-keygen -t ed25519` makes one.
2. SSH comes on with the first key. Log in with:

   ```
   ssh root@<the player's address>
   ```

   The card shows this line with the right address.

Add more keys the same way, one per computer. Each shows its name
(the comment at the end of the line) and a short fingerprint.

## Switch it off

Turn *SSH enabled* off. Your keys stay, so switching it back on is
one tap. Removing a key asks first; removing the last one also
switches SSH off.

## Good to know

- **Backups** include your keys and the on/off switch, so a
  restored player lets you in the same way.
- **Without the phone**: put your public key in a file named
  `authorized_keys` on the player's `MESTRODATA` drive (readable by
  any computer when you plug in the SD card), then start the player.
- **Lines the app doesn't know**: if you wrote the key file by hand
  with extra options, the app leaves those lines as they are and
  tells you how many there are.

How it works on the device: [SSH in depth](../development/image/ssh.md).
