# SSH access

Over SSH — opt-in and key-only. No key ships in the image, root
has no password, there is no console login, and dropbear refuses
passwords (`-s`). To enable it, put your public key at
`authorized_keys` on the `MESTRODATA` partition (FAT, editable from
any PC, before or after the first boot); it becomes
`/root/.ssh/authorized_keys` at boot (`S02data`). Without that file
the daemon does not start and port 22 stays closed
(`S50dropbear`). The host keys live on the data partition too, so
`known_hosts` survives upgrades.
