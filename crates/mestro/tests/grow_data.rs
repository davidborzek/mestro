#![allow(clippy::unwrap_used, clippy::expect_used)]
// test harness helpers: a panic fails the test loudly, which is
// exactly what a test wants

//! `grow-data` (image/board/mestro/rpi4/rootfs-overlay/usr/libexec/mestro)
//! rewrites the data partition of a user's card, so its refusals and
//! its failure paths are run here with the real script under `sh`.
//! No root: the script's `GROW_DATA_*` overrides point it at a fake
//! sysfs, `/proc/mounts`, `/dev` and `/tmp`, and fake `sfdisk`,
//! `partx`, `mkfs.vfat`, `mount`, `umount` and `blkid` on the PATH
//! model the card — a directory that `mount` copies into the mount
//! point and `umount` copies back, a partition table in a file that
//! `partx -u` publishes into the fake sysfs. Every tool call goes to
//! a `calls` log; faults are switched on through environment
//! variables the stubs read.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = "../../image/board/mestro/rpi4/rootfs-overlay/usr/libexec/mestro/grow-data";

const MARKER: &str = "GROW-DATA";
const DISK_SECTORS: u64 = 31_116_288;
const P2_START: u64 = 1_056_768;
const P2_SIZE: u64 = 65_536;

const BLKID: &str = "#!/bin/sh\necho \"$1: LABEL=\\\"MESTRODATA\\\" TYPE=\\\"vfat\\\"\"\n";

const SFDISK: &str = r#"#!/bin/sh
case " $* " in
*" -d "*)
	echo "sfdisk dump" >>"$FAKE/calls"
	cat "$FAKE/table"
	;;
*" -N "*)
	echo "sfdisk grow" >>"$FAKE/calls"
	[ -z "$SFDISK_FAIL_GROW" ] || exit 1
	cat >/dev/null
	printf 'label: dos\n%s %s\n' "$P2_START" "$((DISK_SECTORS - P2_START))" >"$FAKE/table"
	;;
*)
	echo "sfdisk restore" >>"$FAKE/calls"
	[ -z "$SFDISK_FAIL_RESTORE" ] || exit 1
	if [ -n "$SFDISK_RESTORE_NOOP" ]; then
		cat >/dev/null
	else
		cat >"$FAKE/table"
	fi
	;;
esac
"#;

// the kernel learns the table: sysfs gets p2's start and size
const PARTX: &str = r#"#!/bin/sh
echo "partx" >>"$FAKE/calls"
{
	read -r _
	read -r start size
} <"$FAKE/table"
echo "$start" >"$GROW_DATA_SYSFS/mmcblk0p2/start"
echo "$size" >"$GROW_DATA_SYSFS/mmcblk0p2/size"
"#;

// the nth mkfs fails after wiping the card, like a half-done one
const MKFS: &str = r#"#!/bin/sh
echo "mkfs" >>"$FAKE/calls"
n=$(grep -c '^mkfs' "$FAKE/calls")
rm -rf "$FAKE/card"
mkdir "$FAKE/card"
[ "$n" != "$MKFS_FAIL_ON" ]
"#;

const MOUNT: &str = r#"#!/bin/sh
echo "mount $*" >>"$FAKE/calls"
[ ! -e "$FAKE/mounted" ] || exit 32
mode=rw
for a in "$@"; do mnt=$a; [ "$a" = ro ] && mode=ro; done
echo "$mode $mnt" >"$FAKE/mounted"
cp -R "$FAKE/card/." "$mnt/"
"#;

const UMOUNT: &str = r#"#!/bin/sh
echo "umount" >>"$FAKE/calls"
n=$(grep -c '^umount' "$FAKE/calls")
if [ -n "$UMOUNT_FAIL_FROM" ] && [ "$n" -ge "$UMOUNT_FAIL_FROM" ]; then
	exit 32
fi
read -r mode mnt <"$FAKE/mounted"
if [ "$mode" = rw ]; then
	rm -rf "$FAKE/card"
	mkdir "$FAKE/card"
	cp -R "$mnt/." "$FAKE/card/"
fi
rm -rf "${mnt:?}"/*
rm -f "$FAKE/mounted"
"#;

struct Fake {
    dir: tempfile::TempDir,
}

type Files = BTreeMap<String, Vec<u8>>;

impl Fake {
    /// a 16 GiB card whose p2 is 32 MiB and holds `files`
    fn with_card(files: &[(&str, &[u8])]) -> Self {
        let fake = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        for sub in ["bin", "card", "dev", "tmp", "sys/mmcblk0", "sys/mmcblk0p2"] {
            fs::create_dir_all(fake.path(sub)).unwrap();
        }
        for (name, content) in files {
            let file = fake.path("card").join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        fs::write(fake.path("dev/mmcblk0p2"), "").unwrap();
        fs::write(fake.path("proc-mounts"), "").unwrap();
        fs::write(fake.path("calls"), "").unwrap();
        fs::write(fake.path("sys/mmcblk0/size"), format!("{DISK_SECTORS}\n")).unwrap();
        fs::write(fake.path("sys/mmcblk0p2/start"), format!("{P2_START}\n")).unwrap();
        fs::write(fake.path("sys/mmcblk0p2/size"), format!("{P2_SIZE}\n")).unwrap();
        fs::write(
            fake.path("table"),
            format!("label: dos\n{P2_START} {P2_SIZE}\n"),
        )
        .unwrap();
        for (name, body) in [
            ("blkid", BLKID),
            ("sfdisk", SFDISK),
            ("partx", PARTX),
            ("mkfs.vfat", MKFS),
            ("mount", MOUNT),
            ("umount", UMOUNT),
        ] {
            let tool = fake.path("bin").join(name);
            fs::write(&tool, body).unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fake
    }

    /// a fresh flash: the seeded wifi template and the request
    fn fresh() -> Self {
        Self::with_card(&[
            ("wpa_supplicant.conf", b"network={}\n"),
            ("authorized_keys", b"ssh-ed25519 AAAA\n"),
            (MARKER, b""),
        ])
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    /// run the real script; `env` switches the stubs' faults on
    fn run(&self, env: &[(&str, &str)]) {
        let path = format!(
            "{}:{}",
            self.path("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new("sh")
            .arg(SCRIPT)
            .env("PATH", path)
            .env("FAKE", self.dir.path())
            .env("DISK_SECTORS", DISK_SECTORS.to_string())
            .env("P2_START", P2_START.to_string())
            .env("GROW_DATA_SYSFS", self.path("sys"))
            .env("GROW_DATA_PROC_MOUNTS", self.path("proc-mounts"))
            .env("GROW_DATA_DEV", self.path("dev"))
            .env("GROW_DATA_TMP", self.path("tmp"))
            .envs(env.iter().copied())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "grow-data must never fail the boot: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.path("calls")).unwrap()
    }

    fn called(&self, tool: &str) -> usize {
        self.calls()
            .lines()
            .filter(|line| line.starts_with(tool))
            .count()
    }

    fn kmsg(&self) -> String {
        fs::read_to_string(self.path("dev/kmsg")).unwrap_or_default()
    }

    /// p2's start and size as the kernel (the fake sysfs) shows them
    fn p2_geometry(&self) -> (u64, u64) {
        let read = |name: &str| {
            fs::read_to_string(self.path("sys/mmcblk0p2").join(name))
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        };
        (read("start"), read("size"))
    }

    fn card(&self) -> Files {
        files_below(&self.path("card"))
    }

    /// the work directories left in the fake /tmp
    fn leftovers(&self) -> Vec<PathBuf> {
        fs::read_dir(self.path("tmp"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect()
    }
}

fn files_below(root: &Path) -> Files {
    fn walk(root: &Path, dir: &Path, into: &mut Files) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, into);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                into.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut files = Files::new();
    walk(root, root, &mut files);
    files
}

#[test]
fn a_card_without_the_marker_is_left_alone() {
    let fake = Fake::with_card(&[("wpa_supplicant.conf", b"network={}\n")]);
    let before = fake.card();
    fake.run(&[]);
    assert_eq!(fake.card(), before);
    assert_eq!(fake.called("sfdisk"), 0, "{}", fake.calls());
    assert_eq!(fake.called("mkfs"), 0);
    assert_eq!(fake.p2_geometry(), (P2_START, P2_SIZE));
    assert!(fake.leftovers().is_empty());
    assert_eq!(fake.kmsg(), "", "no request, no trace");
}

#[test]
fn a_fresh_card_with_the_marker_grows_and_consumes_it() {
    let fake = Fake::fresh();
    let mut expected = fake.card();
    expected.remove(MARKER);
    fake.run(&[]);
    assert_eq!(fake.card(), expected, "files back, marker gone");
    assert_eq!(
        fake.p2_geometry(),
        (P2_START, DISK_SECTORS - P2_START),
        "p2 spans the card"
    );
    assert_eq!(fake.called("mkfs"), 1);
    assert!(fake.leftovers().is_empty(), "{:?}", fake.leftovers());
    assert!(fake.kmsg().contains("now spans"), "{}", fake.kmsg());
}

#[test]
fn a_mounted_partition_is_left_alone() {
    let fake = Fake::fresh();
    fs::write(
        fake.path("proc-mounts"),
        format!(
            "{} /data vfat rw 0 0\n",
            fake.path("dev/mmcblk0p2").display()
        ),
    )
    .unwrap();
    let before = fake.card();
    fake.run(&[]);
    assert_eq!(fake.card(), before);
    assert_eq!(fake.calls(), "", "no tool was called");
}

#[test]
fn more_than_8_mib_of_data_is_left_alone_and_keeps_the_marker() {
    let big = vec![7u8; 9 << 20];
    let fake = Fake::with_card(&[("tce/big.tcz", &big), (MARKER, b"")]);
    let before = fake.card();
    fake.run(&[]);
    assert_eq!(fake.card(), before);
    assert_eq!(fake.called("sfdisk"), 0, "{}", fake.calls());
    assert_eq!(fake.called("mkfs"), 0);
    assert_eq!(fake.p2_geometry(), (P2_START, P2_SIZE));
    assert!(fake.leftovers().is_empty());
    assert!(fake.kmsg().contains("limit"), "{}", fake.kmsg());
}

#[test]
fn a_failing_sfdisk_restores_the_table_and_keeps_files_and_marker() {
    let fake = Fake::fresh();
    let before = fake.card();
    fake.run(&[("SFDISK_FAIL_GROW", "1")]);
    assert_eq!(fake.card(), before, "files and marker untouched");
    assert_eq!(fake.called("sfdisk restore"), 1, "{}", fake.calls());
    assert_eq!(fake.called("mkfs"), 0, "no filesystem was made");
    assert_eq!(fake.p2_geometry(), (P2_START, P2_SIZE));
    assert!(fake.leftovers().is_empty());
}

#[test]
fn a_failing_mkfs_after_the_grow_goes_back_to_the_old_size_and_refills() {
    let fake = Fake::fresh();
    let before = fake.card();
    fake.run(&[("MKFS_FAIL_ON", "1")]);
    assert_eq!(fake.p2_geometry(), (P2_START, P2_SIZE), "old geometry");
    assert_eq!(fake.called("mkfs"), 2, "{}", fake.calls());
    assert_eq!(fake.card(), before, "the files are back, marker included");
    assert!(fake.leftovers().is_empty(), "{:?}", fake.leftovers());
}

#[test]
fn a_failing_table_restore_makes_no_second_filesystem_and_keeps_the_stash() {
    let fake = Fake::fresh();
    let before = fake.card();
    fake.run(&[("MKFS_FAIL_ON", "1"), ("SFDISK_FAIL_RESTORE", "1")]);
    assert_eq!(fake.called("mkfs"), 1, "{}", fake.calls());
    assert_stash_kept(&fake, &before);
}

#[test]
fn a_restore_that_leaves_the_wrong_geometry_makes_no_second_filesystem() {
    let fake = Fake::fresh();
    let before = fake.card();
    // sfdisk says yes, the table stays the grown one
    fake.run(&[("MKFS_FAIL_ON", "1"), ("SFDISK_RESTORE_NOOP", "1")]);
    assert_eq!(fake.called("mkfs"), 1, "{}", fake.calls());
    assert_stash_kept(&fake, &before);
}

/// the one work directory is left with the stash (the marker in it)
/// and the kernel log names it
fn assert_stash_kept(fake: &Fake, files: &Files) {
    let leftovers = fake.leftovers();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    assert_eq!(&files_below(&leftovers[0].join("stash")), files);
    let kmsg = fake.kmsg();
    let line = kmsg
        .lines()
        .find(|line| line.contains("kept in"))
        .unwrap_or_else(|| panic!("no log line about the stash: {kmsg}"));
    assert!(
        line.contains(&leftovers[0].join("stash").display().to_string()),
        "{line}"
    );
    assert!(line.contains("initramfs"), "{line}");
    assert!(line.contains(MARKER), "{line}");
}

#[test]
fn a_failing_umount_after_the_refill_removes_nothing() {
    let fake = Fake::fresh();
    let before = fake.card();
    // the second umount is the one after the refill; the cleanup's fails too
    fake.run(&[("UMOUNT_FAIL_FROM", "2")]);
    let leftovers = fake.leftovers();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    let work = &leftovers[0];
    assert_eq!(&files_below(&work.join("stash")), &before, "stash kept");
    let mut copied_back = before.clone();
    copied_back.remove(MARKER);
    assert_eq!(
        files_below(&work.join("mnt")),
        copied_back,
        "the mounted filesystem was not walked by a delete"
    );
    assert_eq!(fake.called("mkfs"), 1, "{}", fake.calls());
    assert!(fake.kmsg().contains("kept in"), "{}", fake.kmsg());
}

#[test]
fn a_failing_umount_after_the_copy_off_leaves_the_card_and_the_mount_point() {
    let fake = Fake::fresh();
    let before = fake.card();
    fake.run(&[("UMOUNT_FAIL_FROM", "1")]);
    assert_eq!(fake.called("sfdisk"), 0, "{}", fake.calls());
    assert_eq!(fake.called("mkfs"), 0);
    assert_eq!(fake.card(), before);
    let leftovers = fake.leftovers();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    assert_eq!(
        files_below(&leftovers[0].join("mnt")),
        before,
        "nothing below a possibly mounted mount point was deleted"
    );
}
