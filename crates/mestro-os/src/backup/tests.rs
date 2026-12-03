//! The backup archive's tests: the round trips (plain and
//! passphrase-encrypted), every refusal of a hostile or damaged
//! upload, the caps, and the files that must never be in a
//! backup.

// the tests hand-craft archives and JSON on trusted data — the
// production module keeps its own deny
#![allow(clippy::indexing_slicing)]

use super::*;
use std::fs;

/// the paths of one test device, all under `dir`
fn paths(dir: &Path) -> Paths {
    Paths {
        data_dir: dir.to_path_buf(),
        config_dir: dir.join("config").join("mestro"),
        state_dir: dir.join("state").join("mestro"),
        wpa_conf: dir.join("wpa_supplicant.conf"),
        squeezelite_env: Some(dir.join("state").join("mestro").join("squeezelite.env")),
        mestro_env: Some(dir.join("state").join("mestro").join("mestro.env")),
    }
}

fn meta() -> Meta {
    Meta {
        mestro: "0.1.0 (abc1234)".into(),
        device: "a8724d0c4171".into(),
        created: "2026-06-01T12:00:00+02:00".into(),
    }
}

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(path, text).unwrap();
}

/// a realistic device tree: the allow-listed files, and the ones
/// that must never be picked up
fn device_tree(dir: &Path) {
    write(
        &dir.join("wpa_supplicant.conf"),
        "network={\n\tpsk=\"home\"\n}\n",
    );
    write(
        &dir.join("wpa_supplicant.conf.good"),
        "network={\n\tpsk=\"old\"\n}\n",
    );
    write(
        &dir.join("authorized_keys"),
        "ssh-ed25519 AAAA key@laptop\n",
    );
    write(&dir.join("timezone"), "Europe/Berlin\n");
    write(&dir.join("mestro.env"), "RUST_LOG=mestro=debug\n");
    write(&dir.join("ca-amp-ctrl.env"), "CA_DEVICE=10.0.0.5\n");
    write(
        &dir.join("config").join("mestro").join("config.toml"),
        "[remote]\nport = 80\n",
    );
    write(
        &dir.join("config").join("mestro").join("theme.toml"),
        "[theme]\naccent = \"amber\"\n",
    );
    write(
        &dir.join("state").join("mestro").join("settings.toml"),
        "[system]\n",
    );
    write(
        &dir.join("state").join("mestro").join("squeezelite.env"),
        "OUTPUT=hw:CARD=S3\n",
    );
    write(
        &dir.join("state").join("mestro").join("mestro.env"),
        "TZ=Europe/Berlin\n",
    );
    write(
        &dir.join("dropbear").join("dropbear_ed25519_host_key"),
        "host-key\n",
    );
    write(
        &dir.join("dropbear").join("dropbear_rsa_host_key"),
        "host-key-2\n",
    );
    write(&dir.join("tce").join("my-thing.tcz"), "squashfs-bytes");
    write(&dir.join("tce").join("onboot.lst"), "my-thing.tcz\n");
    // never in a backup
    write(
        &dir.join("state").join("mestro").join("web-pin"),
        "ABCD2345",
    );
    write(
        &dir.join("state")
            .join("mestro")
            .join("trial-boot")
            .join("summary.txt"),
        "ok\n",
    );
    write(
        &dir.join("state").join("mestro").join("device-id"),
        "fallback\n",
    );
    write(&dir.join("GROW-DATA"), "");
    write(&dir.join("notes.txt"), "mine");
    write(
        &dir.join("state")
            .join("mestro")
            .join("trial-boot")
            .join("ota.log"),
        "x",
    );
}

/// a plain tar with the given entries, in order
fn plain_tar(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        tar.append_data(&mut header, Path::new(name), bytes.as_slice())
            .unwrap();
    }
    tar.into_inner().unwrap()
}

/// one tar entry written by hand — the `tar` crate refuses to
/// write a `..` path itself, so the hostile names must come from
/// raw header bytes (what a hand-rolled tool on the other end
/// would send)
fn raw_entry(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(b"0000600\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].fill(b' ');
    header[156] = b'0';
    let cksum: u32 = header.iter().map(|byte| *byte as u32).sum();
    header[148..156].copy_from_slice(format!("{:06o}\0 ", cksum).as_bytes());
    let mut entry = header.to_vec();
    entry.extend_from_slice(bytes);
    let pad = (512 - bytes.len() % 512) % 512;
    entry.extend(std::iter::repeat_n(0, pad));
    entry
}

/// a manifest naming exactly `files`, as JSON bytes
fn manifest(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let manifest = Manifest {
        format: FORMAT_VERSION,
        mestro: "0.1.0 (abc1234)".into(),
        device: "a8724d0c4171".into(),
        created: "2026-06-01T12:00:00+02:00".into(),
        extensions: files.iter().any(|(name, _)| name.starts_with("tce/")),
        files: files
            .iter()
            .map(|(name, bytes)| ManifestFile {
                path: (*name).into(),
                size: bytes.len() as u64,
                sha256: sha256_hex(bytes),
            })
            .collect(),
    };
    serde_json::to_vec(&manifest).unwrap()
}

/// a plain, well-formed archive of `files` (manifest first)
fn plain_archive(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut entries = vec![("manifest.json", manifest(files))];
    entries.extend(files.iter().map(|(name, bytes)| (*name, bytes.clone())));
    plain_tar(&entries)
}

/// an unlimited free-space seam
fn unlimited(_: &Path) -> std::io::Result<u64> {
    Ok(u64::MAX)
}

#[test]
fn a_round_trip_without_a_password_restores_every_file() {
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(&paths(from.path()), &meta(), None, false).unwrap();
    assert!(!archive.starts_with(AGE_MAGIC), "not encrypted");
    let summary = inspect(&archive, None).unwrap();
    assert_eq!(summary.mestro, "0.1.0 (abc1234)");
    assert_eq!(summary.device, "a8724d0c4171");
    assert_eq!(summary.created, "2026-06-01T12:00:00+02:00");
    assert!(!summary.extensions);
    assert_eq!(summary.files, 13, "{summary:?}");

    let to = tempfile::tempdir().unwrap();
    write(
        &to.path().join("state").join("mestro").join("web-pin"),
        "ZZZZ9999",
    );
    let restored = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap();
    assert_eq!(restored, summary);
    // every allow-listed file came over byte-exactly
    for (name, expect) in [
        ("wpa_supplicant.conf", "network={\n\tpsk=\"home\"\n}\n"),
        ("wpa_supplicant.conf.good", "network={\n\tpsk=\"old\"\n}\n"),
        ("authorized_keys", "ssh-ed25519 AAAA key@laptop\n"),
        ("timezone", "Europe/Berlin\n"),
        ("mestro.env", "RUST_LOG=mestro=debug\n"),
        ("ca-amp-ctrl.env", "CA_DEVICE=10.0.0.5\n"),
        ("config/mestro/config.toml", "[remote]\nport = 80\n"),
        ("config/mestro/theme.toml", "[theme]\naccent = \"amber\"\n"),
        ("state/mestro/settings.toml", "[system]\n"),
        ("state/mestro/squeezelite.env", "OUTPUT=hw:CARD=S3\n"),
        ("state/mestro/mestro.env", "TZ=Europe/Berlin\n"),
        ("dropbear/dropbear_ed25519_host_key", "host-key\n"),
    ] {
        assert_eq!(
            fs::read_to_string(to.path().join(name)).unwrap(),
            expect,
            "{name}"
        );
    }
    // the second dropbear key too
    assert_eq!(
        fs::read_to_string(to.path().join("dropbear/dropbear_rsa_host_key")).unwrap(),
        "host-key-2\n"
    );
    // what the backup does not hold stays: a plain backup never
    // contains the pairing PIN, so the device keeps its own
    assert_eq!(
        fs::read_to_string(to.path().join("state").join("mestro").join("web-pin")).unwrap(),
        "ZZZZ9999",
        "a plain backup never carries the web-pin"
    );
}

#[test]
fn a_round_trip_with_a_password_round_trips_through_age() {
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(
        &paths(from.path()),
        &meta(),
        Some("correct horse battery staple"),
        false,
    )
    .unwrap();
    assert!(archive.starts_with(AGE_MAGIC), "encrypted");
    // without the password: PasswordRequired; a wrong one: its own
    // error; neither touched anything
    let to = tempfile::tempdir().unwrap();
    assert_eq!(
        restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err(),
        Error::PasswordRequired
    );
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "something was written"
    );
    assert_eq!(
        restore_with(&paths(to.path()), &archive, Some("wrong"), &unlimited).unwrap_err(),
        Error::WrongPassword
    );
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "something was written"
    );
    // inspect refuses the same way, without any paths at all
    assert_eq!(
        inspect(&archive, None).unwrap_err(),
        Error::PasswordRequired
    );
    assert_eq!(
        inspect(&archive, Some("wrong")).unwrap_err(),
        Error::WrongPassword
    );
    // the right one restores
    let summary = restore_with(
        &paths(to.path()),
        &archive,
        Some("correct horse battery staple"),
        &unlimited,
    )
    .unwrap();
    assert_eq!(
        summary.files, 14,
        "the pairing PIN rides an encrypted backup"
    );
    assert_eq!(
        fs::read_to_string(to.path().join("wpa_supplicant.conf")).unwrap(),
        "network={\n\tpsk=\"home\"\n}\n"
    );
    // the pairing PIN came along — the shape the loader accepts,
    // so the restart pairs every phone that knows it again
    use std::os::unix::fs::PermissionsExt as _;
    let pin = fs::read_to_string(to.path().join("state").join("mestro").join("web-pin")).unwrap();
    assert_eq!(pin.trim(), "ABCD2345");
    assert!(crate::pin::is_well_formed(&pin), "{pin}");
    assert_eq!(
        fs::metadata(to.path().join("state").join("mestro").join("web-pin"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600,
        "the PIN is 0600"
    );
    // an archive without a web-pin leaves the device's own
    let to = tempfile::tempdir().unwrap();
    write(
        &to.path().join("state").join("mestro").join("web-pin"),
        "ZZZZ9999",
    );
    let plain = create(&paths(from.path()), &meta(), None, false).unwrap();
    restore_with(&paths(to.path()), &plain, None, &unlimited).unwrap();
    assert_eq!(
        fs::read_to_string(to.path().join("state").join("mestro").join("web-pin")).unwrap(),
        "ZZZZ9999"
    );
    // a password on a plain archive is simply unused
    assert!(restore_with(&paths(to.path()), &plain, Some("whatever"), &unlimited).is_ok());
}

#[test]
fn the_trial_boot_the_grow_marker_and_foreign_files_never_leave() {
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(&paths(from.path()), &meta(), None, false).unwrap();
    let summary = inspect(&archive, None).unwrap();
    assert_eq!(summary.files, 13, "the exact allow-listed set");
    // nothing else: unpack the tar and look at the names
    let mut tar = tar::Archive::new(std::io::Cursor::new(&archive));
    let mut names: Vec<String> = tar
        .entries()
        .unwrap()
        .map(|entry| {
            entry
                .unwrap()
                .path()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    for forbidden in [
        "web-pin",
        "trial-boot",
        "device-id",
        "GROW-DATA",
        "notes.txt",
        "ota.log",
    ] {
        assert!(
            !names.iter().any(|name| name.contains(forbidden)),
            "{forbidden} is in a plain backup: {names:?}"
        );
    }
    // the encrypted one holds exactly the web-pin on top
    let archive = create(&paths(from.path()), &meta(), Some("pw"), false).unwrap();
    let summary = inspect(&archive, Some("pw")).unwrap();
    assert_eq!(summary.files, 14, "the PIN joins the encrypted set");
    // extensions off by default: no tce entry
    assert!(
        !names.iter().any(|name| name.starts_with("tce/")),
        "the extensions must be opt-in: {names:?}"
    );
}

#[test]
fn a_malformed_pairing_pin_is_refused() {
    let to = tempfile::tempdir().unwrap();
    for bad in ["TOOSHORT", "not-a-pin", "ABCD2345\u{0}extra"] {
        let files = [("state/mestro/web-pin", bad.as_bytes().to_vec())];
        let archive = plain_archive(&files);
        let error = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err();
        assert!(
            matches!(error, Error::Invalid(ref why) if why.contains("pairing PIN")),
            "{bad:?}: {error}"
        );
    }
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "nothing was written"
    );
    // a well-formed one restores and replaces the device's own
    let files = [("state/mestro/web-pin", b"ABCD2345".to_vec())];
    let archive = plain_archive(&files);
    write(
        &to.path().join("state").join("mestro").join("web-pin"),
        "ZZZZ9999",
    );
    restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap();
    assert_eq!(
        fs::read_to_string(to.path().join("state").join("mestro").join("web-pin")).unwrap(),
        "ABCD2345"
    );
}

#[test]
fn extensions_are_opt_in_and_flagged() {
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(&paths(from.path()), &meta(), None, true).unwrap();
    let summary = inspect(&archive, None).unwrap();
    assert!(summary.extensions, "the tce dir holds a .tcz");
    assert_eq!(summary.files, 15, "my-thing.tcz and onboot.lst joined");
    let to = tempfile::tempdir().unwrap();
    restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap();
    assert_eq!(
        fs::read_to_string(to.path().join("tce").join("onboot.lst")).unwrap(),
        "my-thing.tcz\n"
    );
    assert_eq!(
        fs::read(to.path().join("tce").join("my-thing.tcz")).unwrap(),
        b"squashfs-bytes"
    );
    // an empty tce dir does not claim the flag
    let empty = tempfile::tempdir().unwrap();
    fs::create_dir_all(empty.path().join("tce")).unwrap();
    let archive = create(&paths(empty.path()), &meta(), None, true).unwrap();
    assert!(!inspect(&archive, None).unwrap().extensions);
}

#[test]
fn key_files_restore_with_mode_0600() {
    use std::os::unix::fs::PermissionsExt as _;
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(&paths(from.path()), &meta(), None, false).unwrap();
    let to = tempfile::tempdir().unwrap();
    restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap();
    for name in [
        "wpa_supplicant.conf",
        "authorized_keys",
        "dropbear/dropbear_ed25519_host_key",
    ] {
        let mode = fs::metadata(to.path().join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "{name}");
    }
    // the non-secret files keep the default
    let mode = fs::metadata(to.path().join("timezone"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o644, "the umask default");
}

#[test]
fn a_tampered_file_is_refused_and_nothing_is_written() {
    let from = tempfile::tempdir().unwrap();
    device_tree(from.path());
    let archive = create(&paths(from.path()), &meta(), None, false).unwrap();
    // replace the settings entry with different bytes: same
    // length, same name, another hash
    let tampered = {
        let mut plain = archive.clone();
        // flip one byte in the tar payload after the settings
        // entry's header — find the settings content by brute
        // force: the tar holds it verbatim
        let needle = b"[system]\n";
        let at = plain
            .windows(needle.len())
            .position(|window| window == needle)
            .unwrap_or_default();
        plain[at] = b'X';
        plain
    };
    let to = tempfile::tempdir().unwrap();
    let error = restore_with(&paths(to.path()), &tampered, None, &unlimited).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("tampered") || why.contains("damaged")),
        "{error}"
    );
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "a refused archive must not write anything"
    );
}

#[test]
fn a_manifest_that_lies_about_a_file_is_refused() {
    // the manifest names the original hash, the entry differs
    let files = [("state/mestro/settings.toml", b"[system]\n".to_vec())];
    let mut entries = vec![("manifest.json", manifest(&files))];
    entries.push(("state/mestro/settings.toml", b"[Xystem]\n".to_vec()));
    let archive = plain_tar(&entries);
    let error = inspect(&archive, None).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("tampered")),
        "{error}"
    );
    // a manifest that lists a file the archive does not hold
    let files = [("state/mestro/settings.toml", b"[system]\n".to_vec())];
    let archive = plain_tar(&[("manifest.json", manifest(&files))]);
    assert!(matches!(
        inspect(&archive, None).unwrap_err(),
        Error::Invalid(ref why) if why.contains("does not match")
    ));
}

#[test]
fn traversal_symlinks_and_foreign_entries_are_refused() {
    let to = tempfile::tempdir().unwrap();
    let settings = b"[system]\n".to_vec();
    for (name, error_part) in [
        ("../../../etc/passwd", "not part of a mestro backup"),
        ("/etc/passwd", "not part of a mestro backup"),
        ("state/mestro/device-id", "not part of a mestro backup"),
        (
            "state/mestro/trial-boot/summary.txt",
            "not part of a mestro backup",
        ),
        ("GROW-DATA", "not part of a mestro backup"),
        ("config/mestro/../evil.toml", "not part of a mestro backup"),
        ("dropbear/../authorized_keys", "not part of a mestro backup"),
        ("notes.txt", "not part of a mestro backup"),
        ("tce/evil.txt", "not part of a mestro backup"),
    ] {
        // the manifest stays honest about both entries: the
        // allow-list refusal is what must fire
        let files = [
            ("state/mestro/settings.toml", settings.clone()),
            (name, b"evil".to_vec()),
        ];
        let mut archive = raw_entry("manifest.json", &manifest(&files));
        for (file, bytes) in &files {
            archive.extend(raw_entry(file, bytes));
        }
        let error = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err();
        assert!(
            matches!(error, Error::Invalid(ref why) if why.contains(error_part)),
            "{name}: {error}"
        );
    }
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "nothing may be written by a refused archive"
    );
    // the manifest listing a foreign name is refused too
    let files = [("../../../etc/passwd", b"evil".to_vec())];
    let archive = plain_tar(&[("manifest.json", manifest(&files))]);
    assert!(matches!(
        inspect(&archive, None).unwrap_err(),
        Error::Invalid(ref why) if why.contains("not part of a mestro backup")
    ));
}

#[test]
fn a_symlink_entry_is_refused() {
    let to = tempfile::tempdir().unwrap();
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    tar.append_data(&mut header, Path::new("authorized_keys"), std::io::empty())
        .unwrap();
    let archive = tar.into_inner().unwrap();
    let error = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("more than regular files")),
        "{error}"
    );
}

#[test]
fn a_duplicate_entry_is_refused() {
    let files = [
        ("state/mestro/settings.toml", b"[system]\n".to_vec()),
        ("state/mestro/settings.toml", b"[system]\n".to_vec()),
    ];
    let mut entries = vec![("manifest.json", manifest(&files[..1]))];
    entries.extend(files.iter().cloned());
    let archive = plain_tar(&entries);
    assert!(matches!(
        inspect(&archive, None).unwrap_err(),
        Error::Invalid(ref why) if why.contains("twice")
    ));
}

#[test]
fn a_newer_format_version_is_refused() {
    let files = [("state/mestro/settings.toml", b"[system]\n".to_vec())];
    let mut newer = manifest(&files);
    let mut value: serde_json::Value = serde_json::from_slice(&newer).unwrap();
    value["format"] = serde_json::json!(FORMAT_VERSION + 1);
    newer = serde_json::to_vec(&value).unwrap();
    let archive = plain_tar(&[
        ("manifest.json", newer),
        ("state/mestro/settings.toml", b"[system]\n".to_vec()),
    ]);
    let to = tempfile::tempdir().unwrap();
    let error = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("newer mestro")),
        "{error}"
    );
    assert!(fs::read_dir(to.path()).unwrap().count() == 0);
    // the current version passes, an older one would too
    let archive = plain_archive(&files);
    assert!(restore_with(&paths(to.path()), &archive, None, &unlimited).is_ok());
}

#[test]
fn the_caps_are_enforced() {
    // an archive beyond the upload cap
    let error = inspect(&[0u8; MAX_ARCHIVE_BYTES + 1], None).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("too large")),
        "{error}"
    );
    // a payload beyond the no-extensions cap: one big allow-listed file
    let big = vec![b'x'; (MAX_TOTAL_BYTES + 1) as usize];
    let files = [("state/mestro/settings.toml", big)];
    let archive = plain_archive(&files);
    let to = tempfile::tempdir().unwrap();
    let error = restore_with(&paths(to.path()), &archive, None, &unlimited).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("too large")),
        "{error}"
    );
    assert!(fs::read_dir(to.path()).unwrap().count() == 0);
    // one entry beyond the entry cap, under the total cap because
    // it rides the extensions flag
    let big = vec![b'x'; (MAX_ENTRY_BYTES + 1) as usize];
    let mut manifest = manifest(&[]);
    let mut value: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    value["extensions"] = serde_json::json!(true);
    manifest = serde_json::to_vec(&value).unwrap();
    let archive = plain_tar(&[
        ("manifest.json", manifest),
        ("tce/big.tcz", big),
        ("tce/onboot.lst", b"big.tcz\n".to_vec()),
    ]);
    let error = inspect(&archive, None).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("too large")),
        "{error}"
    );
    // create refuses the same payload
    let from = tempfile::tempdir().unwrap();
    fs::create_dir_all(from.path().join("tce")).unwrap();
    let big = vec![b'x'; (MAX_ENTRY_BYTES + 1) as usize];
    fs::write(from.path().join("tce").join("big.tcz"), &big).unwrap();
    let error = create(&paths(from.path()), &meta(), None, true).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("too large")),
        "{error}"
    );
}

#[test]
fn the_extensions_flag_must_match_the_entries() {
    let files = [("tce/my-thing.tcz", b"squashfs-bytes".to_vec())];
    let mut manifest = manifest(&files);
    let mut value: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    value["extensions"] = serde_json::json!(false);
    manifest = serde_json::to_vec(&value).unwrap();
    let archive = plain_tar(&[
        ("manifest.json", manifest),
        ("tce/my-thing.tcz", b"squashfs-bytes".to_vec()),
    ]);
    assert!(matches!(
        inspect(&archive, None).unwrap_err(),
        Error::Invalid(ref why) if why.contains("extensions")
    ));
}

#[test]
fn a_restore_without_space_writes_nothing() {
    let from = tempfile::tempdir().unwrap();
    write(
        &from
            .path()
            .join("state")
            .join("mestro")
            .join("settings.toml"),
        "[system]\n",
    );
    let archive = create(&paths(from.path()), &meta(), None, false).unwrap();
    let to = tempfile::tempdir().unwrap();
    let error = restore_with(&paths(to.path()), &archive, None, &|_| Ok(10)).unwrap_err();
    assert!(matches!(error, Error::NoSpace { free: 10, .. }), "{error}");
    assert!(
        fs::read_dir(to.path()).unwrap().count() == 0,
        "nothing was written"
    );
    // an unreadable store is not a refusal
    let ok = restore_with(&paths(to.path()), &archive, None, &|_| {
        Err(std::io::Error::other("no statvfs"))
    });
    assert!(ok.is_ok());
}

#[test]
fn a_broken_archive_is_a_clear_error() {
    // garbage, not a tar and not age
    let error = inspect(b"not a backup at all", None).unwrap_err();
    assert!(matches!(error, Error::Invalid(_)), "{error}");
    // an age file that is not a passphrase one
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(0);
    tar.append_data(&mut header, Path::new("x"), std::io::empty())
        .unwrap();
    let plain = tar.into_inner().unwrap();
    let mut fake_age = AGE_MAGIC.to_vec();
    fake_age.extend_from_slice(&plain);
    let error = inspect(&fake_age, Some("pw")).unwrap_err();
    assert!(
        matches!(error, Error::Invalid(ref why) if why.contains("not a mestro backup")),
        "{error}"
    );
    // no manifest at all
    let archive = plain_tar(&[]);
    assert!(matches!(
        inspect(&archive, None).unwrap_err(),
        Error::Invalid(ref why) if why.contains("no manifest")
    ));
}

#[test]
fn the_data_dir_follows_its_build_variable() {
    assert_eq!(DATA_DIR, option_env!("MESTRO_DATA_DIR").unwrap_or("/data"));
}

#[test]
fn build_rs_reruns_on_every_variable_read_here() {
    let build_rs = include_str!("../../build.rs");
    let source = include_str!("mod.rs");
    let vars: Vec<&str> = source
        .split("option_env!(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|var| var.starts_with("MESTRO_"))
        .collect();
    assert!(!vars.is_empty());
    for var in vars {
        assert!(
            build_rs.contains(&format!("\"{var}\"")),
            "build.rs must emit rerun-if-env-changed for {var}"
        );
    }
}
