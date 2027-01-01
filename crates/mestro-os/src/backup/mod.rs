//! The backup archive: everything a player needs to come back —
//! the allow-listed files of the data partition as one tar,
//! optionally age-encrypted with a passphrase (the file opens
//! with the plain `age` CLI anywhere). One `manifest.json` at the
//! archive root names the format version, the mestro version,
//! the device id and every file with its size and sha256.
//!
//! A restore checks the whole archive before it writes anything:
//! every entry must be a regular file whose archive name matches
//! the allow-list exactly (no `..`, no absolute paths, no
//! duplicates), the manifest must list exactly the entries with
//! matching sizes and hashes, the format version must not be
//! newer than this build. Only then are the files written — each
//! atomically, key files mode 0600 (the data partition is FAT and
//! ignores the mode, but the discipline costs nothing) — and the
//! caller restarts the player.
//!
//! The archive names are a fixed vocabulary (`wpa_supplicant.conf`,
//! `config/mestro/<name>.toml`, …) that maps onto the configured
//! device paths — a build that moves the wifi conf or the config
//! dir still reads and writes the same archive. What a restore
//! replaces and keeps: the files in the backup are replaced,
//! everything else on the device stays (no wipe).

// an uploaded archive is untrusted input
#![deny(clippy::indexing_slicing)]

use crate::paths::setting;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

/// the format of this module's archives; bumped only on a
/// breaking change. A restore refuses a newer version (older
/// ones stay readable)
pub const FORMAT_VERSION: u32 = 1;

/// the biggest archive accepted (and the biggest one created) —
/// the upload endpoint refuses anything larger before reading it
pub const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

/// the whole payload without extensions (settings, config, wifi,
/// SSH keys — kilobytes in practice)
const MAX_TOTAL_BYTES: u64 = 1024 * 1024;
/// the whole payload with the tce extensions in
const MAX_TOTAL_WITH_EXTENSIONS: u64 = 64 * 1024 * 1024;
/// one entry (an extension can be this big)
const MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
/// files at most (the manifest excluded)
const MAX_FILES: usize = 512;
/// what a restore wants free on the data partition on top of the
/// payload (FAT clusters, the tmp files of the atomic writes)
const SPACE_MARGIN: u64 = 512 * 1024;

/// the age file header — what tells an encrypted archive from a
/// plain tar
const AGE_MAGIC: &[u8] = b"age-encryption.org/v1\n";

/// the scrypt work factor both sides of the archive use (age's
/// r=8, p=1): 2^18 needs 128·N·r = 256 MiB and well under a second
/// on a Pi 4 — the RAM budget one untrusted upload may force.
/// age's own calibration targets ~1 s on the encrypting machine
/// and would accept up to four more on decrypt; the explicit
/// number keeps an uploaded archive inside this device's budget,
/// and the files mestro writes always open on the same device
const SCRYPT_LOG_N: u8 = 18;

/// the data partition's mount point: the root of the archive's
/// relative names (authorized_keys, the timezone file, the user's
/// env files, the dropbear host keys, the tce extensions)
pub const DATA_DIR: &str = setting(option_env!("MESTRO_DATA_DIR"), "/data");

/// every file the archive may hold, with the absolute paths it
/// maps to — all parameters so the tests run on temp dirs; only
/// [`Paths::device`] reads the image's build settings
#[derive(Debug, Clone, PartialEq)]
pub struct Paths {
    /// /data: authorized_keys, timezone, *.env, dropbear/, tce/
    pub data_dir: PathBuf,
    /// $XDG_CONFIG_HOME/mestro (image: /data/config/mestro)
    pub config_dir: PathBuf,
    /// $XDG_STATE_HOME/mestro (image: /data/state/mestro)
    pub state_dir: PathBuf,
    /// the wifi credentials (the image's build setting; its
    /// `.good` sibling is derived from it)
    pub wpa_conf: PathBuf,
    /// squeezelite's env file (the audio module's build setting —
    /// None without feature `audio-output`, and the matching
    /// archive name is refused then)
    pub squeezelite_env: Option<PathBuf>,
    /// mestro's own env file (the timezone module's build
    /// setting — None without feature `timezone`, and the
    /// matching archive name is refused then)
    pub mestro_env: Option<PathBuf>,
    /// the SSH off marker (the ssh module's build setting — None
    /// without feature `ssh`, and the matching archive name is
    /// refused then): a backup carries the switch, so a restore
    /// cannot resurrect SSH the user switched off
    pub ssh_off: Option<PathBuf>,
}

impl Paths {
    /// the device locations, from the image's build settings and
    /// the base-dir spec (the image sets XDG_CONFIG_HOME=/data/config
    /// and XDG_STATE_HOME=/data/state in S50mestro)
    pub fn device() -> Self {
        Self {
            data_dir: PathBuf::from(DATA_DIR),
            config_dir: crate::paths::config_dir(),
            state_dir: crate::paths::state_dir(),
            wpa_conf: PathBuf::from(crate::wifi::paths::WPA_CONF),
            squeezelite_env: squeezelite_env(),
            mestro_env: mestro_env(),
            ssh_off: ssh_off(),
        }
    }

    /// the last-good sibling of the wifi conf — named the way the
    /// wifi lane names it (shared with this crate's `wifi::paths`)
    fn wpa_good(&self) -> PathBuf {
        crate::wifi::paths::good_conf(&self.wpa_conf)
    }

    /// the absolute path an allow-listed archive name restores to
    /// (None when this build has no place for it)
    fn target(&self, name: &str, kind: Kind) -> Option<PathBuf> {
        match kind {
            Kind::WpaConf => Some(self.wpa_conf.clone()),
            Kind::WpaGood => Some(self.wpa_good()),
            Kind::AuthorizedKeys | Kind::Timezone | Kind::RootEnv => Some(self.data_dir.join(name)),
            Kind::Config => Some(self.config_dir.join(rest(name, "config/mestro/"))),
            Kind::Settings => Some(self.state_dir.join("settings.toml")),
            Kind::SqueezeliteEnv => self.squeezelite_env.clone(),
            Kind::MestroEnv => self.mestro_env.clone(),
            Kind::SshOff => self.ssh_off.clone(),
            Kind::WebPin => Some(self.state_dir.join("web-pin")),
            Kind::Dropbear => Some(self.data_dir.join(name)),
            Kind::Extension => Some(self.data_dir.join(name)),
        }
    }
}

/// the audio module owns the env file's build setting; without
/// the feature nobody writes (or backs up) the file
#[cfg(feature = "audio-output")]
fn squeezelite_env() -> Option<PathBuf> {
    Some(PathBuf::from(crate::audio::squeezelite::SQUEEZELITE_ENV))
}
#[cfg(not(feature = "audio-output"))]
fn squeezelite_env() -> Option<PathBuf> {
    None
}

/// the timezone module owns the env file's build setting; without
/// the feature nobody writes (or backs up) the file
#[cfg(feature = "timezone")]
fn mestro_env() -> Option<PathBuf> {
    Some(PathBuf::from(crate::timezone::ENV_FILE))
}
#[cfg(not(feature = "timezone"))]
fn mestro_env() -> Option<PathBuf> {
    None
}

/// the ssh module owns the off marker's build setting; without
/// the feature nobody writes (or backs up) the marker
#[cfg(feature = "ssh")]
fn ssh_off() -> Option<PathBuf> {
    Some(PathBuf::from(crate::ssh::OFF_MARKER))
}
#[cfg(not(feature = "ssh"))]
fn ssh_off() -> Option<PathBuf> {
    None
}

/// the part of an allow-listed name after `prefix`
fn rest<'a>(name: &'a str, prefix: &str) -> &'a str {
    name.strip_prefix(prefix).unwrap_or_default()
}

/// what the archive says about itself (the restore summary is a
/// subset of it)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    mestro: String,
    device: String,
    created: String,
    extensions: bool,
    files: Vec<ManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ManifestFile {
    path: String,
    size: u64,
    sha256: String,
}

/// what a create call knows about the player (the caller supplies
/// it — this crate knows neither the version nor the device id)
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    /// the app version, as `hello` reports it
    pub mestro: String,
    /// the stable device id
    pub device: String,
    /// the creation time, RFC 3339
    pub created: String,
}

/// what an inspect or a restore reports back to the caller
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// the creation time, RFC 3339
    pub created: String,
    /// the mestro version the backup was made with
    pub mestro: String,
    /// the device it was made on (informational — a restore onto
    /// another device works)
    pub device: String,
    /// whether tce extensions are in
    pub extensions: bool,
    /// the number of files
    pub files: usize,
    /// the payload size in bytes
    pub bytes: u64,
}

/// why a backup or a restore failed
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// the archive is encrypted and no passphrase was given
    PasswordRequired,
    /// the passphrase does not open the archive
    WrongPassword,
    /// not a mestro backup, damaged, tampered, outside the
    /// allow-list, over the caps, or a newer format version —
    /// the message says which
    Invalid(String),
    /// the data partition cannot hold the restore
    NoSpace { needed: u64, free: u64 },
    /// the data partition is not mounted (the restore would land
    /// in the RAM rootfs and evaporate on the next boot)
    NotMounted,
    /// reading or writing the device's files failed
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PasswordRequired => {
                write!(f, "this backup is encrypted — a password is required")
            }
            Self::WrongPassword => write!(f, "wrong password — nothing was changed"),
            Self::Invalid(why) => write!(f, "not a usable backup: {why}"),
            Self::NoSpace { needed, free } => write!(
                f,
                "not enough space on the data partition ({} of {} free)",
                needed, free
            ),
            Self::NotMounted => write!(
                f,
                "the data partition is not mounted — reboot the player and try again"
            ),
            Self::Io(why) => write!(f, "{why}"),
        }
    }
}

/// what an allow-listed archive name is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    WpaConf,
    WpaGood,
    AuthorizedKeys,
    Timezone,
    /// one *.env at the data root (the user's escape hatch,
    /// mestro.env included)
    RootEnv,
    /// one *.toml in the config dir
    Config,
    Settings,
    SqueezeliteEnv,
    MestroEnv,
    /// the SSH off marker — an empty file, carried like the rest
    /// of the switch state
    SshOff,
    /// the pairing PIN — only an encrypted backup holds it
    /// (every paired phone's cookie derives from it); a restore
    /// validates its shape before it is written
    WebPin,
    /// one file in dropbear's host-key dir
    Dropbear,
    /// one tce extension or the onboot list
    Extension,
}

impl Kind {
    /// the entry writes with mode 0600 (FAT ignores it; the
    /// discipline stays for the day it stops ignoring)
    fn secret(self) -> bool {
        matches!(
            self,
            Kind::WpaConf | Kind::WpaGood | Kind::AuthorizedKeys | Kind::Dropbear | Kind::WebPin
        )
    }
}

/// the allow-list: exactly these archive names, nothing else. The
/// web↔device contract — documented in
/// docs/development/remote-protocol.md — and the restore's whole
/// traversal defense: nothing that does not match exactly can be
/// written
fn kind_of(name: &str) -> Option<Kind> {
    match name {
        "wpa_supplicant.conf" => return Some(Kind::WpaConf),
        "wpa_supplicant.conf.good" => return Some(Kind::WpaGood),
        "authorized_keys" => return Some(Kind::AuthorizedKeys),
        "timezone" => return Some(Kind::Timezone),
        "state/mestro/settings.toml" => return Some(Kind::Settings),
        "state/mestro/squeezelite.env" => return Some(Kind::SqueezeliteEnv),
        "state/mestro/mestro.env" => return Some(Kind::MestroEnv),
        "state/mestro/ssh-off" => return Some(Kind::SshOff),
        "state/mestro/web-pin" => return Some(Kind::WebPin),
        _ => {}
    }
    // one *.toml in the config dir
    if name.starts_with("config/mestro/") && file_name(rest(name, "config/mestro/"), "toml") {
        return Some(Kind::Config);
    }
    // one file in dropbear's host-key dir
    if name.starts_with("dropbear/") && file_name(rest(name, "dropbear/"), "") {
        return Some(Kind::Dropbear);
    }
    // the extensions: one *.tcz or the onboot list
    let tce = name.strip_prefix("tce/");
    if tce.is_some_and(|file| file == "onboot.lst" || file_name(file, "tcz")) {
        return Some(Kind::Extension);
    }
    // one *.env at the data root
    if file_name(name, "env") {
        return Some(Kind::RootEnv);
    }
    None
}

/// the characters FAT cannot carry in a long name
const FAT_INVALID: &[char] = &['"', '*', '/', ':', '<', '>', '?', '\\', '|'];

/// DOS's reserved device stems — with or without an extension,
/// case-insensitive
const FAT_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// FAT's long-name limit minus the temp suffix the atomic writer
/// appends (`.{pid}.{counter}.tmp` — a u64 counter is 20 digits)
const FAT_NAME_MAX: usize = 255 - 34;

/// the FAT rules a restored file name must obey: none of the
/// characters the filesystem refuses, no control characters, no
/// trailing dot or space, short enough for the atomic writer's
/// temp sibling, and none of DOS's reserved stems — anything
/// else would fail (or fold) on the data partition
fn fat_safe(name: &str) -> bool {
    if name.len() > FAT_NAME_MAX
        || name
            .chars()
            .any(|c| c.is_ascii_control() || FAT_INVALID.contains(&c))
        || name.ends_with('.')
        || name.ends_with(' ')
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or_default();
    !FAT_RESERVED.contains(&stem.to_ascii_uppercase().as_str())
}

/// the FAT-normalized form of an archive name: components
/// lowercased with trailing dots and spaces stripped — what the
/// data partition sees as the name
fn fat_key(name: &str) -> String {
    name.split('/')
        .map(|part| {
            part.to_ascii_lowercase()
                .trim_end_matches(['.', ' '])
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// one safe path segment: no separators, no NUL, no `.` or `..`,
/// not empty, ASCII only and FAT-clean — a non-ASCII name would
/// fold to the same FAT file as a lowercased one (or worse) and
/// the data partition cannot carry it faithfully anyway. With
/// `ext` empty the extension is not checked
fn file_name(name: &str, ext: &str) -> bool {
    if name.is_empty()
        || !name.is_ascii()
        || name.contains('/')
        || name.contains('\0')
        || name == "."
        || name == ".."
        || !fat_safe(name)
    {
        return false;
    }
    if ext.is_empty() {
        return true;
    }
    let Some((stem, tail)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && !tail.is_empty() && tail == ext
}

/// what a device holds for the archive: the archive name and
/// the bytes
struct Gathered {
    name: String,
    bytes: Vec<u8>,
}

/// one named file, hashed — None when it is not there (a fresh
/// device holds little)
fn read_gathered(name: String, path: PathBuf) -> Result<Option<Gathered>, Error> {
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Io(format!("read {}: {e}", path.display()))),
    };
    if bytes.len() as u64 > MAX_ENTRY_BYTES {
        return Err(Error::Invalid(format!(
            "{} is too large for a backup",
            path.display()
        )));
    }
    Ok(Some(Gathered { name, bytes }))
}

/// every regular file of one directory under one archive prefix,
/// optionally only one extension (missing directories contribute
/// nothing)
fn gather_dir(dir: &Path, prefix: &str, ext: Option<&str>) -> Result<Vec<Gathered>, Error> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut gathered = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.metadata().map(|meta| meta.is_file()).unwrap_or(false) {
            continue;
        }
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if ext.is_some_and(|ext| !file_name(file, ext)) {
            continue;
        }
        let name = if prefix.is_empty() {
            file.to_string()
        } else {
            format!("{prefix}/{file}")
        };
        if let Some(file) = read_gathered(name, path)? {
            gathered.push(file);
        }
    }
    Ok(gathered)
}

/// the whole archive: the allow-listed files of a device, as a
/// tar with a `manifest.json` at its root — age-encrypted with
/// `password` when one is given, plain otherwise. `extensions`
/// adds the tce dir (off by default: extensions can be large and
/// re-installable)
pub fn create(
    paths: &Paths,
    meta: &Meta,
    password: Option<&str>,
    extensions: bool,
) -> Result<Vec<u8>, Error> {
    let mut gathered = Vec::new();
    // the wifi conf and its last-good sibling (the archive names
    // are the fixed vocabulary; the paths are the build's)
    if let Some(file) = read_gathered("wpa_supplicant.conf".into(), paths.wpa_conf.clone())? {
        gathered.push(file);
    }
    if let Some(file) = read_gathered("wpa_supplicant.conf.good".into(), paths.wpa_good())? {
        gathered.push(file);
    }
    // the root: authorized_keys, timezone, the user's *.env
    for name in ["authorized_keys", "timezone"] {
        if let Some(file) = read_gathered(name.into(), paths.data_dir.join(name))? {
            gathered.push(file);
        }
    }
    gathered.extend(gather_dir(&paths.data_dir, "", Some("env"))?);
    // the config dir
    gathered.extend(gather_dir(
        &paths.config_dir,
        "config/mestro",
        Some("toml"),
    )?);
    // the state files
    if let Some(file) = read_gathered(
        "state/mestro/settings.toml".into(),
        paths.state_dir.join("settings.toml"),
    )? {
        gathered.push(file);
    }
    if let Some(env) = &paths.squeezelite_env {
        if let Some(file) = read_gathered("state/mestro/squeezelite.env".into(), env.clone())? {
            gathered.push(file);
        }
    }
    if let Some(env) = &paths.mestro_env {
        if let Some(file) = read_gathered("state/mestro/mestro.env".into(), env.clone())? {
            gathered.push(file);
        }
    }
    // the SSH off marker: carried so a restore cannot resurrect
    // SSH the user switched off (absent = on)
    if let Some(marker) = &paths.ssh_off {
        if let Some(file) = read_gathered("state/mestro/ssh-off".into(), marker.clone())? {
            gathered.push(file);
        }
    }
    // the pairing PIN: only an encrypted backup holds it (the
    // pairing of every phone that ever typed it derives from
    // it); a plain one never leaves the device
    if password.is_some() {
        if let Some(file) = read_gathered(
            "state/mestro/web-pin".into(),
            paths.state_dir.join("web-pin"),
        )? {
            gathered.push(file);
        }
    }
    // dropbear's host keys
    gathered.extend(gather_dir(
        &paths.data_dir.join("dropbear"),
        "dropbear",
        None,
    )?);
    // the extensions, on request: every *.tcz plus the onboot
    // list (the allow-list in full). The flag says what is
    // actually in the archive — the onboot list alone counts too,
    // or the restore's own consistency check would refuse it
    let mut has_extensions = false;
    if extensions {
        let tce_dir = paths.data_dir.join("tce");
        let mut tce = gather_dir(&tce_dir, "tce", Some("tcz"))?;
        if let Some(onboot) = read_gathered("tce/onboot.lst".into(), tce_dir.join("onboot.lst"))? {
            tce.push(onboot);
        }
        has_extensions = !tce.is_empty();
        gathered.extend(tce);
    }
    gathered.sort_by(|a, b| a.name.cmp(&b.name));
    gathered.dedup_by(|a, b| a.name == b.name);
    if gathered.len() > MAX_FILES {
        return Err(Error::Invalid(format!(
            "{} files is too many for a backup",
            gathered.len()
        )));
    }
    let total: u64 = gathered.iter().map(|file| file.bytes.len() as u64).sum();
    let cap = if has_extensions {
        MAX_TOTAL_WITH_EXTENSIONS
    } else {
        MAX_TOTAL_BYTES
    };
    if total > cap {
        return Err(Error::Invalid(
            "the files are too large for a backup (extensions included?)".into(),
        ));
    }
    let manifest = Manifest {
        format: FORMAT_VERSION,
        mestro: meta.mestro.clone(),
        device: meta.device.clone(),
        created: meta.created.clone(),
        extensions: has_extensions,
        files: gathered
            .iter()
            .map(|file| ManifestFile {
                path: file.name.clone(),
                size: file.bytes.len() as u64,
                sha256: sha256_hex(&file.bytes),
            })
            .collect(),
    };
    let manifest_bytes =
        serde_json::to_vec(&manifest).map_err(|e| Error::Io(format!("manifest: {e}")))?;
    let mut tar = tar::Builder::new(Vec::new());
    append_entry(&mut tar, "manifest.json", &manifest_bytes)?;
    for file in &gathered {
        append_entry(&mut tar, &file.name, &file.bytes)?;
    }
    let plain = tar
        .into_inner()
        .map_err(|e| Error::Io(format!("pack the backup: {e}")))?;
    let archive = match password {
        Some(password) => encrypt(&plain, password)?,
        None => plain,
    };
    // what the download serves must be restorable: the archive
    // itself stays under the upload cap (the tar headers and the
    // age wrapper add overhead on top of the payload)
    if archive.len() > MAX_ARCHIVE_BYTES {
        return Err(Error::Invalid(
            "the backup would be too large for a restore — leave the extensions out".into(),
        ));
    }
    Ok(archive)
}

/// one regular file into the tar
fn append_entry(tar: &mut tar::Builder<Vec<u8>>, name: &str, bytes: &[u8]) -> Result<(), Error> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o600);
    tar.append_data(&mut header, Path::new(name), bytes)
        .map_err(|e| Error::Io(format!("pack {name}: {e}")))
}

/// the tar, age-encrypted with the passphrase (scrypt recipient —
/// the file opens with the plain `age` CLI anywhere)
fn encrypt(plain: &[u8], password: &str) -> Result<Vec<u8>, Error> {
    let mut recipient =
        age::scrypt::Recipient::new(age::secrecy::SecretString::new(password.into()));
    // see SCRYPT_LOG_N: a file this build writes must open on the
    // device that reads it, so the work factor never exceeds the
    // decrypt budget
    recipient.set_work_factor(SCRYPT_LOG_N);
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
        .map_err(|e| Error::Io(format!("age: {e}")))?;
    let mut out = Vec::with_capacity(plain.len() + 1024);
    let mut writer = encryptor
        .wrap_output(&mut out)
        .map_err(|e| Error::Io(format!("age: {e}")))?;
    writer
        .write_all(plain)
        .and_then(|()| writer.finish())
        .map_err(|e| Error::Io(format!("age: {e}")))?;
    Ok(out)
}

/// what a parse holds: the manifest and every file's bytes
struct Parsed {
    manifest: Manifest,
    entries: BTreeMap<String, Vec<u8>>,
}

/// decrypt (or take) the tar and validate it completely: every
/// entry a regular file on the allow-list, no duplicates, the
/// caps respected, the manifest's version not newer, and the
/// manifest listing exactly the entries with matching sizes and
/// hashes. Nothing is written here
fn parse(archive: &[u8], password: Option<&str>) -> Result<Parsed, Error> {
    if archive.len() > MAX_ARCHIVE_BYTES {
        return Err(Error::Invalid("the backup is too large".into()));
    }
    let encrypted = archive.starts_with(AGE_MAGIC);
    let plain: Vec<u8> = if encrypted {
        let password = password.ok_or(Error::PasswordRequired)?;
        decrypt(archive, password)?
    } else {
        archive.to_vec()
    };
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    // the data partition is FAT: names that differ only in case
    // are one file there, so they are duplicates here
    let mut lowered: BTreeSet<String> = BTreeSet::new();
    let mut tar = tar::Archive::new(std::io::Cursor::new(plain));
    let files = tar
        .entries()
        .map_err(|e| Error::Invalid(format!("damaged archive: {e}")))?;
    for entry in files {
        let mut entry = entry.map_err(|e| Error::Invalid(format!("damaged archive: {e}")))?;
        if entry.header().entry_type() != tar::EntryType::Regular {
            return Err(Error::Invalid(
                "the archive holds more than regular files".into(),
            ));
        }
        let name = entry
            .path()
            .map_err(|e| Error::Invalid(format!("damaged archive: {e}")))?
            .to_string_lossy()
            .into_owned();
        // the manifest is the archive's own file; everything else
        // must be allow-listed
        if name != "manifest.json" && kind_of(&name).is_none() {
            return Err(Error::Invalid(format!(
                "\"{name}\" is not part of a mestro backup"
            )));
        }
        let size = entry.size();
        if size > MAX_ENTRY_BYTES {
            return Err(Error::Invalid(format!("\"{name}\" is too large")));
        }
        if entries.contains_key(&name) {
            return Err(Error::Invalid(format!("\"{name}\" appears twice")));
        }
        if !lowered.insert(fat_key(&name)) {
            return Err(Error::Invalid(format!(
                "\"{name}\" and another entry fold into one FAT file"
            )));
        }
        let mut bytes = Vec::with_capacity(size as usize);
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Invalid(format!("damaged archive: {e}")))?;
        entries.insert(name, bytes);
    }
    let Some(manifest_bytes) = entries.remove("manifest.json") else {
        return Err(Error::Invalid("no manifest".into()));
    };
    if entries.len() > MAX_FILES {
        return Err(Error::Invalid("too many files".into()));
    }
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| Error::Invalid(format!("unreadable manifest: {e}")))?;
    if manifest.format > FORMAT_VERSION {
        return Err(Error::Invalid(
            "made by a newer mestro — update the player first".into(),
        ));
    }
    for listed in &manifest.files {
        if listed.path == "manifest.json" || kind_of(&listed.path).is_none() {
            return Err(Error::Invalid(format!(
                "the manifest lists \"{}\" — not part of a mestro backup",
                listed.path
            )));
        }
    }
    let has_extensions = entries
        .keys()
        .any(|name| kind_of(name) == Some(Kind::Extension));
    if has_extensions && !manifest.extensions {
        return Err(Error::Invalid(
            "the manifest does not match the archive (extensions)".into(),
        ));
    }
    let total: u64 = entries.values().map(|bytes| bytes.len() as u64).sum();
    let cap = if has_extensions {
        MAX_TOTAL_WITH_EXTENSIONS
    } else {
        MAX_TOTAL_BYTES
    };
    if total > cap {
        return Err(Error::Invalid("the backup is too large".into()));
    }
    // the manifest must list exactly the entries, each with its
    // size and hash
    let mut listed = BTreeMap::new();
    for file in &manifest.files {
        if listed.insert(file.path.as_str(), file).is_some() {
            return Err(Error::Invalid(format!(
                "the manifest lists \"{}\" twice",
                file.path
            )));
        }
    }
    if listed.len() != entries.len() || listed.keys().any(|name| !entries.contains_key(*name)) {
        return Err(Error::Invalid(
            "the manifest does not match the archive".into(),
        ));
    }
    for (name, bytes) in &entries {
        let Some(listed) = listed.get(name.as_str()) else {
            return Err(Error::Invalid(
                "the manifest does not match the archive".into(),
            ));
        };
        if listed.size != bytes.len() as u64 || listed.sha256 != sha256_hex(bytes) {
            return Err(Error::Invalid(format!(
                "\"{name}\" is damaged or was tampered with"
            )));
        }
        // the pairing PIN is the one entry with a shape beyond its
        // hash — the loader's rule, shared with this crate's `pin`
        if kind_of(name) == Some(Kind::WebPin) {
            // it never travels unencrypted (every paired phone's
            // cookie derives from it) — a plain archive has no
            // business carrying one
            if !encrypted {
                return Err(Error::Invalid(
                    "the pairing PIN only travels in an encrypted backup".into(),
                ));
            }
            if !crate::pin::is_well_formed(&String::from_utf8_lossy(bytes)) {
                return Err(Error::Invalid(format!("\"{name}\" is not a pairing PIN")));
            }
        }
        // the settings overlay is the one entry the restore does
        // not write itself — it hands its content to the caller,
        // whose settings handle replaces the in-memory tree and
        // persists. The full parse happens HERE, in the preflight,
        // so a broken overlay fails the restore before the first
        // byte of any file moves (the same rule the loader applies)
        if kind_of(name) == Some(Kind::Settings) {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| Error::Invalid("the archived settings are not valid UTF-8".into()))?;
            if toml::from_str::<toml::Value>(text).is_err() {
                return Err(Error::Invalid(
                    "the archived settings are not valid TOML".into(),
                ));
            }
        }
    }
    Ok(Parsed { manifest, entries })
}

/// the passphrase decrypt: a wrong one is its own error; anything
/// else is a damaged or foreign file
fn decrypt(archive: &[u8], password: &str) -> Result<Vec<u8>, Error> {
    let passphrase = age::secrecy::SecretString::new(password.into());
    let decryptor = age::Decryptor::new_buffered(archive)
        .map_err(|e| Error::Invalid(format!("not a mestro backup: {e}")))?;
    if !decryptor.is_scrypt() {
        return Err(Error::Invalid(
            "not a mestro backup (no passphrase in it)".into(),
        ));
    }
    let mut identity = age::scrypt::Identity::new(passphrase);
    // an uploaded archive is untrusted: age's own ceiling is
    // "calibrated + 4", which can be far beyond this device's
    // RAM — the explicit budget keeps one decrypt attempt at
    // 256 MiB (see SCRYPT_LOG_N)
    identity.set_max_work_factor(SCRYPT_LOG_N);
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|e| match e {
            age::DecryptError::DecryptionFailed => Error::WrongPassword,
            other => Error::Invalid(format!("damaged archive: {other}")),
        })?;
    let mut plain = Vec::new();
    reader
        .read_to_end(&mut plain)
        .map_err(|e| Error::Invalid(format!("damaged archive: {e}")))?;
    Ok(plain)
}

/// the summary of a parsed archive
fn summary(parsed: &Parsed) -> Summary {
    Summary {
        created: parsed.manifest.created.clone(),
        mestro: parsed.manifest.mestro.clone(),
        device: parsed.manifest.device.clone(),
        extensions: parsed.manifest.extensions,
        files: parsed.entries.len(),
        bytes: parsed
            .entries
            .values()
            .map(|bytes| bytes.len() as u64)
            .sum(),
    }
}

/// validate an uploaded archive and report what it holds — the
/// same checks a restore makes, but nothing is written and no
/// restart happens
pub fn inspect(archive: &[u8], password: Option<&str>) -> Result<Summary, Error> {
    parse(archive, password).map(|parsed| summary(&parsed))
}

/// validate the archive completely (see [`parse`]), then write
/// every file atomically. Files on the device that the backup
/// does not hold stay as they are. The caller restarts the player
pub fn restore(paths: &Paths, archive: &[u8], password: Option<&str>) -> Result<Outcome, Error> {
    restore_with(paths, archive, password, &space_on, &data_dir_mounted)
}

/// what a restore leaves behind: the summary and the archived
/// settings overlay — the one file the job does NOT write. The
/// caller hands the overlay to its settings handle, which
/// replaces the in-memory tree and persists through its normal
/// atomic save, so no flush or restart can race the file
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub summary: Summary,
    /// the archived `state/mestro/settings.toml`, None when the
    /// backup holds none (the device keeps its own)
    pub settings: Option<Vec<u8>>,
}

/// [`restore`] with the device seams injected — the tests pin the
/// refusals
pub fn restore_with(
    paths: &Paths,
    archive: &[u8],
    password: Option<&str>,
    space: &dyn Fn(&Path) -> std::io::Result<Space>,
    mounted: &dyn Fn(&Path) -> bool,
) -> Result<Outcome, Error> {
    // a restore into an unmounted data dir would write into the
    // RAM rootfs and evaporate on the next boot — refuse instead
    if !mounted(&paths.data_dir) {
        return Err(Error::NotMounted);
    }
    let parsed = parse(archive, password)?;
    // the settings overlay rides the Outcome, not the write loop
    let settings = parsed.entries.get("state/mestro/settings.toml").cloned();
    // every target resolves and is writable-in-principle before
    // the first byte moves: a late "no place for this file" must
    // not leave half the restore done
    let mut targets: Vec<(PathBuf, Kind, Vec<u8>)> = Vec::with_capacity(parsed.entries.len());
    for (name, bytes) in &parsed.entries {
        let Some(kind) = kind_of(name) else {
            return Err(Error::Invalid(format!(
                "\"{name}\" is not part of a mestro backup"
            )));
        };
        // the overlay is written by the settings handle after the
        // job, not here — a flush or restart can never race it
        if kind == Kind::Settings {
            continue;
        }
        let Some(target) = paths.target(name, kind) else {
            // feature `timezone` off: the env file is nobody's
            // to write in this build
            return Err(Error::Invalid(format!(
                "\"{name}\" has no place on this player"
            )));
        };
        if target.file_name().is_none() || target.as_os_str().is_empty() {
            return Err(Error::Invalid(format!(
                "\"{name}\" has no place on this player"
            )));
        }
        targets.push((target, kind, bytes.clone()));
    }
    // the free-space check: every file rounded up to the store's
    // cluster size, twice (the atomic write holds the tmp copy
    // briefly), plus a fixed margin — the settings overlay rides
    // the Outcome, and its later commit-then-save lands on the
    // same store: it counts too (the overlay's own atomic save
    // holds its tmp copy briefly)
    if let Ok(space) = space(&paths.data_dir) {
        let cluster = space.cluster.max(1);
        let rounded = |bytes: u64| bytes.div_ceil(cluster) * cluster;
        let mut bytes: u64 = targets
            .iter()
            .map(|(_, _, bytes)| rounded(bytes.len() as u64))
            .sum();
        if let Some(settings) = &settings {
            bytes += rounded(settings.len() as u64);
        }
        let needed = bytes * 2 + SPACE_MARGIN;
        if needed > space.free {
            return Err(Error::NoSpace {
                needed,
                free: space.free,
            });
        }
    }
    // the keys and the SSH marker change under the SSH settings'
    // lock, so an ssh op never interleaves with the restore
    #[cfg(feature = "ssh")]
    let _ssh = crate::ssh::lock();
    for (target, kind, bytes) in &targets {
        let written = if kind.secret() {
            crate::atomic_file::write_atomic_bytes_mode(target, bytes, 0o600)
        } else {
            crate::atomic_file::write_atomic_bytes(target, bytes)
        };
        written.map_err(Error::Io)?;
    }
    // the restored keys and switch take effect now: dropbear's copy
    // follows, a switched-off backup takes a running daemon down.
    // A failure is the restore's error: the files are right (the
    // next boot applies them), but the running daemon may not be
    // Only on the device itself: a restore into other paths (the
    // tests' temp dirs) has no daemon of its own to steer
    #[cfg(feature = "ssh")]
    if paths.ssh_off.as_deref() == Some(Path::new(crate::ssh::OFF_MARKER))
        && crate::ssh::available(crate::ssh::CTL)
    {
        crate::ssh::reconcile_locked(&crate::ssh::device_paths())
            .map_err(|e| Error::Io(format!("the files are restored, but SSH: {e}")))?;
    }
    Ok(Outcome {
        summary: summary(&parsed),
        settings,
    })
}

/// what the free-space check needs: the bytes available and the
/// store's allocation granularity (FAT's cluster size)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    /// bytes available to an unprivileged writer
    pub free: u64,
    /// the store's cluster size
    pub cluster: u64,
}

/// the space on the store at `path`
pub fn space_on(path: &Path) -> std::io::Result<Space> {
    let stat = rustix::fs::statvfs(path)?;
    Ok(Space {
        free: stat.f_bavail.saturating_mul(stat.f_frsize),
        cluster: stat.f_frsize.max(1),
    })
}

/// tmpfs's and ramfs's filesystem magics — a data "partition"
/// living on either is RAM: the restore would report success
/// and evaporate on the next boot
const TMPFS_MAGIC: i64 = 0x0102_1994;
const RAMFS_MAGIC: i64 = 0x8584_58f6;

/// is a RAM filesystem (tmpfs, ramfs)?
fn is_ram_fs(f_type: i64) -> bool {
    f_type == TMPFS_MAGIC || f_type == RAMFS_MAGIC
}

/// is the directory a mounted, persistent filesystem of its
/// own? Two things must hold: it is not the root filesystem
/// (st_dev differs — the image mounts the data partition at
/// `MESTRO_DATA_DIR`, and a failed mount means writing into the
/// RAM rootfs), and statfs does not report a RAM filesystem
/// (tmpfs/ramfs — e.g. a bind mount of a directory on /run:
/// another device id, but nothing survives the boot)
pub fn data_dir_mounted(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let devices = match (std::fs::metadata(dir), std::fs::metadata(Path::new("/"))) {
        (Ok(dir), Ok(root)) => dir.dev() != root.dev(),
        _ => return false,
    };
    devices
        && rustix::fs::statfs(dir)
            .map(|stat| !is_ram_fs(stat.f_type))
            .unwrap_or(false)
}

/// the sha256 of `bytes`, lowercase hex
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
