# Extensions (tcz)

The kiosk boots through `kinit` (the initramfs `/init`, which the
kernel runs by default): the initramfs
root is combined with every extension into one live root via
overlayfs (piCore's package model — see kinit in the rootfs
overlay). An extension is a squashfs image of a complete file
tree; installing one is a file copy:

```sh
scp my-thing.tcz root@<pi>:/data/tce/
ssh root@<pi> mestro-reboot   # active after the next boot
```

Loading order: filename order, or the order of
`/data/tce/onboot.lst` (one filename per line, `#` comments) when it
exists, which also limits the selection. A later extension shadows
an earlier one; the base system always loses against an extension.

Building a tcz needs any Linux box with `squashfs-tools`:

```sh
mksquashfs <dir> my-thing.tcz -comp xz -noappend
```

Three sourcing recipes, pick by situation:

| Source | Recipe |
|---|---|
| Buildroot package (`BR2_PACKAGE_*`) | `make <pkg>` in a copy of the buildroot tree with the same defconfig, extract the package's files from `output/target`, mksquashfs — exact toolchain match |
| Prebuilt standalone tarball (python-build-standalone, Go tools, …) | unpack, mksquashfs — binaries built against older glibc run against the image's glibc 2.41 |
| Your own files | arrange a directory tree as it should appear under /, mksquashfs |

Everything on `/data` survives OTA upgrades — the upgrade only swaps
the kernel image, never the data partition. Re-flashing the card
writes a fresh data partition: copy `/data/tce` off first — or
make a backup with the extensions included (Settings → System →
Backup on the phone app; the restore puts the extensions back).
