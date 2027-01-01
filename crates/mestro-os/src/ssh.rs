//! The SSH settings (feature `ssh`): the authorized-keys file on
//! the data partition is the one source of truth — the web app
//! edits it through the `ssh` op, the FAT partition stays
//! hand-editable and every backup carries it. Writing it mirrors
//! the root copy dropbear reads (S02data copies it at boot), so
//! a change reaches the running daemon per login. On/off is a
//! marker file the image's init scripts honour (S02data,
//! S50dropbear): off keeps the keys, on needs at least one key.
//! Starting and stopping dropbear rides the image's ctl command
//! (a build setting, like squeezelite's restart).

// the key lines come from a paired phone — untrusted input
#![deny(clippy::indexing_slicing)]

use crate::paths::setting;
use base64ct::{Base64, Encoding as _};
use sha2::Digest;
use std::path::Path;

/// the authorized keys on the data partition (FAT, hand-editable,
/// in every backup) — the one source of truth
pub const KEYS: &str = setting(option_env!("MESTRO_SSH_KEYS"), "/data/authorized_keys");

/// dropbear's copy of the keys (S02data's destination at boot):
/// written with every change, so the running daemon picks a new
/// key up per login
pub const ROOT_KEYS: &str = setting(
    option_env!("MESTRO_SSH_ROOT_KEYS"),
    "/root/.ssh/authorized_keys",
);

/// the marker that keeps SSH off (its absence means on); S02data
/// and S50dropbear skip while it exists — the same literal as the
/// image's init scripts name
pub const OFF_MARKER: &str = setting(
    option_env!("MESTRO_SSH_OFF_MARKER"),
    "/data/state/mestro/ssh-off",
);

/// dropbear's pid file, read to learn whether SSH runs
pub const PIDFILE: &str = setting(option_env!("MESTRO_SSH_PIDFILE"), "/var/run/dropbear.pid");

/// the command that starts and stops dropbear, with `start`/`stop`
/// as its one argument (split on whitespace, no shell)
pub const CTL: &str = setting(option_env!("MESTRO_SSH_CTL"), "/etc/init.d/S50dropbear");

/// longest key line accepted (a real one is under 600 bytes, an
/// RSA-4096 with a long comment included)
const MAX_LINE_LEN: usize = 16 * 1024;

/// the types a key line may declare (`sk-` = OpenSSH security
/// keys); anything else — options included, they never parse as
/// the first token — is refused
const TYPES: &[&str] = &[
    "ssh-ed25519",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "ssh-rsa",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

/// the sha256 fingerprint of a key blob, exactly `ssh-keygen -lf`:
/// `SHA256:` + base64 without padding
pub fn fingerprint(blob: &[u8]) -> String {
    use base64ct::Base64Unpadded;
    format!(
        "SHA256:{}",
        Base64Unpadded::encode_string(&sha2::Sha256::digest(blob))
    )
}

/// one parsed key line: `<type> <base64 blob> [comment]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedKey {
    pub key_type: String,
    /// the base64 blob as the line wrote it
    pub blob_b64: String,
    /// the decoded blob — dedupe and fingerprint read it
    blob: Vec<u8>,
    /// the comment ("" = none); never written back normalized
    pub comment: String,
    /// [`fingerprint`] of the blob
    pub fingerprint: String,
}

/// the type string the blob embeds as its first field
fn embedded_type(blob: &[u8]) -> Option<&[u8]> {
    let len = u32::from_be_bytes(blob.get(..4)?.try_into().ok()?) as usize;
    blob.get(4..4usize.checked_add(len)?)
}

/// parse one key line: type from the allow-list, a base64 blob whose
/// embedded type matches, an optional comment. Refused: options
/// (their first token is never a bare type), control characters,
/// CR/LF inside, lines over 16 KiB, a damaged blob
pub fn parse_line(line: &str) -> Result<ParsedKey, String> {
    let line = line.trim();
    if line.len() > MAX_LINE_LEN {
        return Err(format!("the key line is over {MAX_LINE_LEN} bytes"));
    }
    if line.bytes().any(|b| b.is_ascii_control()) {
        return Err("the key line holds a control character".into());
    }
    let (key_type, rest) = line
        .split_once(' ')
        .ok_or("a key line is \"<type> <key>\"")?;
    if !TYPES.contains(&key_type) {
        return Err(format!("{key_type:?} is not a supported key type"));
    }
    let (blob_b64, comment) = rest.split_once(' ').unwrap_or((rest, ""));
    let comment = comment.trim_start();
    if blob_b64.is_empty() {
        return Err("the key line has no key".into());
    }
    let blob =
        Base64::decode_vec(blob_b64).map_err(|_| "the key blob is not valid base64".to_string())?;
    let embedded = embedded_type(&blob).ok_or("the key blob is damaged")?;
    if embedded != key_type.as_bytes() {
        return Err(format!("the key blob is not a {key_type} key"));
    }
    let fingerprint = fingerprint(&blob);
    Ok(ParsedKey {
        key_type: key_type.to_string(),
        blob_b64: blob_b64.to_string(),
        blob,
        comment: comment.to_string(),
        fingerprint,
    })
}

/// one line of the keys file: a parsed key, or a line that is not
/// one (hand-written options belong to someone — kept as written,
/// reported as unknown, never dropped or rewritten)
enum Entry {
    Key(ParsedKey),
    Unknown(String),
}

impl Entry {
    /// a key only when it carries this fingerprint
    fn is_key_with(&self, fingerprint: &str) -> bool {
        matches!(self, Entry::Key(key) if key.fingerprint == fingerprint)
    }

    /// the blob, for the dedupe
    fn blob(&self) -> Option<&[u8]> {
        match self {
            Entry::Key(key) => Some(&key.blob),
            Entry::Unknown(_) => None,
        }
    }
}

/// every change to the keys, the marker and the daemon runs under
/// this lock: two ops interleaving their write and their mirror
/// could leave a removed key in dropbear's copy
static MUTATION: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    // a panicked holder left no half state the next op cares about:
    // every op re-reads the files
    MUTATION
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// the keys file as lines: a missing file is no entries, empty
/// lines are dropped. Split on LF only, so an unknown line keeps
/// its CR. A file that cannot be read (not UTF-8, an I/O error) is
/// an error: writing over it would lose what is in it
fn read_entries(keys: &Path) -> Result<Vec<Entry>, String> {
    let text = match std::fs::read_to_string(keys) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "cannot read {}: {e} — fix it by hand",
                keys.display()
            ))
        }
    };
    Ok(text
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| match parse_line(line) {
            Ok(key) => Entry::Key(key),
            Err(_) => Entry::Unknown(line.to_string()),
        })
        .collect())
}

/// the file as it is written: every entry on its own line
fn render(entries: &[Entry]) -> String {
    let mut text = String::new();
    for entry in entries {
        match entry {
            Entry::Key(key) => {
                let line = format!("{} {} {}", key.key_type, key.blob_b64, key.comment);
                text.push_str(line.trim_end());
            }
            Entry::Unknown(line) => text.push_str(line),
        }
        text.push('\n');
    }
    text
}

/// one key as the status reports it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInfo {
    /// [`fingerprint`] — the remove op's handle
    pub fingerprint: String,
    pub key_type: String,
    pub comment: String,
}

/// what the `ssh status` op reports
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// the off marker is absent (on needs at least one key)
    pub enabled: bool,
    /// dropbear answered its pid file
    pub running: bool,
    pub keys: Vec<KeyInfo>,
    /// lines the parser refused — kept as they are, never dropped
    pub unknown_lines: usize,
}

/// the files and the command the SSH settings work on — all
/// parameters so the tests run on temp dirs; only the production
/// call sites read the build constants
pub struct Paths<'a> {
    pub keys: &'a Path,
    pub root_keys: &'a Path,
    pub off_marker: &'a Path,
    pub pidfile: &'a Path,
    pub ctl: &'a str,
}

/// the device locations, from the image's build settings
pub fn device_paths() -> Paths<'static> {
    Paths {
        keys: Path::new(KEYS),
        root_keys: Path::new(ROOT_KEYS),
        off_marker: Path::new(OFF_MARKER),
        pidfile: Path::new(PIDFILE),
        ctl: CTL,
    }
}

/// the capability hello reports: the ctl command's program exists
pub fn available(ctl: &str) -> bool {
    let Some(program) = ctl.split_whitespace().next() else {
        return false;
    };
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|dirs| std::env::split_paths(&dirs).any(|dir| dir.join(program).is_file()))
}

/// does dropbear run? Its pid file names a live pid
fn running(paths: &Paths) -> bool {
    std::fs::read_to_string(paths.pidfile)
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .is_some_and(|pid| pid > 0 && crate::signal(pid, 0).is_ok())
}

/// how long a stop waits for dropbear to be gone
const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// stop dropbear and make sure it is gone: the init script's word
/// alone is not proof, and a switch that says off must mean off
fn stop(paths: &Paths) -> Result<(), String> {
    ctl(paths, "stop")?;
    let deadline = std::time::Instant::now() + STOP_WAIT;
    while running(paths) {
        if std::time::Instant::now() > deadline {
            return Err("dropbear is still running after the stop".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

/// run the ctl command with the verb (`start`/`stop`) appended —
/// no shell, output dropped (dropbear is a daemon of that command)
fn ctl(paths: &Paths, verb: &str) -> Result<(), String> {
    ctl_within(paths, verb, CTL_WAIT)
}

/// how long the init script may take: it runs under the SSH lock,
/// and a hung one must not hold every later switch and restore
const CTL_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

fn ctl_within(paths: &Paths, verb: &str, wait: std::time::Duration) -> Result<(), String> {
    let mut words = paths.ctl.split_whitespace();
    let program = words.next().ok_or("no ssh ctl command")?;
    let mut child = std::process::Command::new(program)
        .args(words)
        .arg(verb)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} {verb}: {e}"))?;
    let deadline = std::time::Instant::now() + wait;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program} {verb} did not finish in {}s",
                    wait.as_secs()
                ));
            }
            Err(e) => return Err(format!("{program} {verb}: {e}")),
        }
    };
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} {verb} exited with {status}"))
}

/// the keys file, written atomically, and mirrored to dropbear's
/// copy: 0600 in a 0700 dir, so the running daemon reads a new
/// key per login
fn write_keys(paths: &Paths, entries: &[Entry]) -> Result<(), String> {
    let text = render(entries);
    crate::atomic_file::write_atomic(paths.keys, &text)?;
    // fail closed: a copy that did not follow may still hold a
    // removed key — the daemon goes down until the copy is right
    // again (enable mirrors before it starts)
    mirror_keys(paths.root_keys, &text).map_err(|e| {
        let stopped = stop(paths).is_ok();
        format!(
            "{e}; SSH {} until it is switched on again",
            if stopped {
                "was stopped"
            } else {
                "could not be stopped"
            }
        )
    })
}

/// the root copy: the dir is 0700 before the file exists under its
/// name, the file 0600 from the moment it exists
fn mirror_keys(root_keys: &Path, text: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    if let Some(dir) = root_keys.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("chmod {}: {e}", dir.display()))?;
    }
    crate::atomic_file::write_atomic_mode(root_keys, text, 0o600)
}

/// what the keys file holds right now: the switch state, the keys,
/// the count of lines that are not keys
pub fn status(paths: &Paths) -> Status {
    let entries = read_entries(paths.keys).unwrap_or_default();
    let keys = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Key(key) => Some(KeyInfo {
                fingerprint: key.fingerprint.clone(),
                key_type: key.key_type.clone(),
                comment: key.comment.clone(),
            }),
            Entry::Unknown(_) => None,
        })
        .collect();
    Status {
        enabled: !paths.off_marker.exists(),
        running: running(paths),
        keys,
        unknown_lines: entries
            .iter()
            .filter(|entry| matches!(entry, Entry::Unknown(_)))
            .count(),
    }
}

/// add one key line: deduplicated by its blob (a different comment
/// on the same key is still the same key), written atomically to
/// the keys file and mirrored to dropbear's copy. Off stays off;
/// on with no daemon (a fresh device, or the last key was removed)
/// starts it — like the image does at boot when a key exists. The
/// start is best effort: the key is saved either way, and `status`
/// reports a daemon that did not come up
pub fn add(paths: &Paths, line: &str) -> Result<KeyInfo, String> {
    let key = parse_line(line)?;
    let _guard = lock();
    let mut entries = read_entries(paths.keys)?;
    if entries.iter().any(|entry| entry.blob() == Some(&key.blob)) {
        return Err(format!(
            "this key is already in the list ({})",
            key.fingerprint
        ));
    }
    let info = KeyInfo {
        fingerprint: key.fingerprint.clone(),
        key_type: key.key_type.clone(),
        comment: key.comment.clone(),
    };
    entries.push(Entry::Key(key));
    write_keys(paths, &entries)?;
    if !paths.off_marker.exists() && !running(paths) {
        if let Err(e) = ctl(paths, "start") {
            tracing::warn!("ssh: key added, but the daemon did not start: {e}");
        }
    }
    Ok(info)
}

/// remove the key with this fingerprint (as `status` reports it).
/// The other keys and the unknown lines stay; removing the last
/// key while SSH is on stops it — an empty list can keep nobody
/// out, and the image would not start it at the next boot either
pub fn remove(paths: &Paths, fingerprint: &str) -> Result<(), String> {
    let _guard = lock();
    let mut entries = read_entries(paths.keys)?;
    let before = entries.len();
    entries.retain(|entry| !entry.is_key_with(fingerprint));
    if entries.len() == before {
        return Err(format!("no key with fingerprint {fingerprint:?}"));
    }
    write_keys(paths, &entries)?;
    let has_keys = entries.iter().any(|entry| matches!(entry, Entry::Key(_)));
    if !has_keys && running(paths) {
        stop(paths)?;
    }
    Ok(())
}

/// bring dropbear's copy and the daemon in line with the files
/// after something else wrote them (a backup restore): the marker
/// or no key means down, otherwise the copy follows and it runs
pub fn reconcile(paths: &Paths) -> Result<(), String> {
    let _guard = lock();
    reconcile_locked(paths)
}

/// [`reconcile`] for a caller that already holds [`lock`]
pub(crate) fn reconcile_locked(paths: &Paths) -> Result<(), String> {
    let entries = read_entries(paths.keys)?;
    let has_keys = entries.iter().any(|entry| matches!(entry, Entry::Key(_)));
    if paths.off_marker.exists() || !has_keys {
        return if running(paths) { stop(paths) } else { Ok(()) };
    }
    // fail closed, like write_keys: a copy that did not follow may
    // still hold a key the restore took away
    if let Err(e) = mirror_keys(paths.root_keys, &render(&entries)) {
        let stopped = stop(paths).is_ok();
        return Err(format!(
            "{e}; SSH {}",
            if stopped {
                "was stopped"
            } else {
                "could not be stopped"
            }
        ));
    }
    if running(paths) {
        Ok(())
    } else {
        ctl(paths, "start")
    }
}

/// switch SSH on: needs at least one key, then the marker goes and
/// dropbear starts (a daemon already running stays as it is)
pub fn enable(paths: &Paths) -> Result<(), String> {
    let _guard = lock();
    let entries = read_entries(paths.keys)?;
    if !entries.iter().any(|entry| matches!(entry, Entry::Key(_))) {
        return Err("SSH needs a key first — add one".into());
    }
    // a boot with the marker skipped dropbear's copy (S02data): put
    // it back before the daemon looks for it
    mirror_keys(paths.root_keys, &render(&entries))?;
    if paths.off_marker.exists() {
        std::fs::remove_file(paths.off_marker)
            .map_err(|e| format!("remove {}: {e}", paths.off_marker.display()))?;
    }
    if !running(paths) {
        ctl(paths, "start")?;
    }
    Ok(())
}

/// switch SSH off: the marker keeps it off across boots, the
/// running daemon stops — the keys stay
pub fn disable(paths: &Paths) -> Result<(), String> {
    let _guard = lock();
    crate::atomic_file::write_atomic(paths.off_marker, "")?;
    if running(paths) {
        stop(paths)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    /// a real `ssh-keygen` line (throwaway key, no private data):
    /// pins the parse and the fingerprint against the real format
    const REAL_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMEZIJWG/4W4kWu7AoyvFbhhsYVwn+JmZU7TdetExyIO user@example";
    const REAL_FINGERPRINT: &str = "SHA256:BL+1kCc0oNDlL5ZGxeOeo88sEG17JgXiR3AmAys70+4";

    #[test]
    fn the_ssh_settings_follow_their_build_variables() {
        assert_eq!(
            KEYS,
            option_env!("MESTRO_SSH_KEYS").unwrap_or("/data/authorized_keys")
        );
        assert_eq!(
            ROOT_KEYS,
            option_env!("MESTRO_SSH_ROOT_KEYS").unwrap_or("/root/.ssh/authorized_keys")
        );
        assert_eq!(
            OFF_MARKER,
            option_env!("MESTRO_SSH_OFF_MARKER").unwrap_or("/data/state/mestro/ssh-off")
        );
        assert_eq!(
            PIDFILE,
            option_env!("MESTRO_SSH_PIDFILE").unwrap_or("/var/run/dropbear.pid")
        );
        assert_eq!(
            CTL,
            option_env!("MESTRO_SSH_CTL").unwrap_or("/etc/init.d/S50dropbear")
        );
    }

    #[test]
    fn build_rs_reruns_on_every_variable_read_here() {
        let build_rs = include_str!("../build.rs");
        let source = include_str!("ssh.rs");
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

    /// a well-formed key line of any allowed type: the blob embeds
    /// the type string itself, the rest is filler — exactly what
    /// the parser checks
    fn key_line(key_type: &str, filler: &[u8], comment: &str) -> String {
        let mut blob = (key_type.len() as u32).to_be_bytes().to_vec();
        blob.extend_from_slice(key_type.as_bytes());
        blob.extend_from_slice(filler);
        format!(
            "{key_type} {} {comment}",
            base64ct::Base64::encode_string(&blob)
        )
    }

    /// the filler that makes each type's blob distinct
    fn filler(seed: u8) -> Vec<u8> {
        [seed, seed.wrapping_add(1), seed.wrapping_add(2), seed].to_vec()
    }

    #[test]
    fn a_real_key_line_parses_with_ssh_keygens_fingerprint() {
        let key = parse_line(REAL_KEY).unwrap();
        assert_eq!(key.key_type, "ssh-ed25519");
        assert_eq!(key.comment, "user@example");
        assert_eq!(key.fingerprint, REAL_FINGERPRINT);
        // the fingerprint never carries padding
        assert!(!key.fingerprint.contains('='));
        // round-trips through render byte for byte
        assert_eq!(render(&[Entry::Key(key.clone())]), format!("{REAL_KEY}\n"));
    }

    #[test]
    fn every_allowed_type_parses_and_other_lines_do_not() {
        for key_type in TYPES {
            let line = key_line(key_type, &filler(1), "user@example");
            let key = parse_line(&line).unwrap();
            assert_eq!(key.key_type, *key_type, "{line}");
            assert_eq!(key.fingerprint, fingerprint(&key.blob));
        }
        for (line, why) in [
            ("", "empty"),
            ("   ", "blank"),
            ("ssh-ed25519", "no blob"),
            ("ssh-ed25519 ", "empty blob"),
            ("ssh-ed25519 !!!!", "not base64"),
            (
                &key_line("ssh-ed25519", &filler(2), "x")
                    .replacen("ssh-ed25519", "ssh-rsa", 1)
                    .replacen("AAAAC", "AAAAB", 1),
                "the blob says another type",
            ),
            ("ssh-dss AAAAC3NzaC1kc3MAAA user@example", "a retired type"),
            (
                "command=\"/bin/sh\" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAA user@example",
                "options are not supported",
            ),
            (
                &format!("{} {}", "ssh-ed25519", "A".repeat(MAX_LINE_LEN)),
                "over the cap",
            ),
            ("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAA com\rment", "a CR"),
            ("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAA com\tment", "a tab"),
            ("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAA com\u{7f}ment", "DEL"),
            (
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAA com\u{1b}ment",
                "an escape",
            ),
        ] {
            assert!(parse_line(line).is_err(), "{why}: {line:?}");
        }
        // surrounding whitespace is tolerated (a textarea's trailing
        // newline), a comment may hold spaces and UTF-8
        let spaced = "  ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMEZIJWG/4W4kWu7AoyvFbhhsYVwn+JmZU7TdetExyIO  phone in the Küche \n";
        let key = parse_line(spaced).unwrap();
        assert_eq!(key.comment, "phone in the Küche");
        // no comment is fine too
        let bare = REAL_KEY.split_once(" user@").unwrap().0;
        assert_eq!(parse_line(bare).unwrap().comment, "");
    }

    #[test]
    fn a_damaged_blob_is_refused() {
        // the length prefix says more bytes than the blob holds
        let mut blob = 64u32.to_be_bytes().to_vec();
        blob.extend_from_slice(b"ssh-ed25519");
        let line = format!(
            "ssh-ed25519 {} user@example",
            base64ct::Base64::encode_string(&blob)
        );
        assert!(parse_line(&line).is_err(), "{line}");
        // an empty blob is damaged as well
        let line = format!(
            "ssh-ed25519 {} user@example",
            base64ct::Base64::encode_string(b"")
        );
        assert!(parse_line(&line).is_err(), "{line}");
    }

    /// the fake device: temp dirs, a ctl script that records the
    /// verbs it was called with (`fail` makes it exit 1), a
    /// pidfile that names this test process when `up`
    struct Device {
        _dir: tempfile::TempDir,
        keys: PathBuf,
        root_keys: PathBuf,
        off_marker: PathBuf,
        pidfile: PathBuf,
        record: PathBuf,
        ctl: String,
    }

    impl Device {
        fn new(fail: bool) -> Self {
            Self::with_stop(fail, true)
        }

        /// `stop_works`: a stop removes the pid file, like the real
        /// script's daemon going away; false = a daemon that stays
        fn with_stop(fail: bool, stop_works: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let ctl = dir.path().join("S50dropbear");
            let record = dir.path().join("ctl.log");
            let pidfile = dir.path().join("run/dropbear.pid");
            let on_stop = if stop_works {
                format!("[ \"$1\" = stop ] && rm -f '{}'\n", pidfile.display())
            } else {
                String::new()
            };
            std::fs::write(
                &ctl,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n{on_stop}{}\n",
                    record.display(),
                    if fail { "exit 1" } else { "exit 0" }
                ),
            )
            .unwrap();
            std::fs::set_permissions(&ctl, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self {
                keys: dir.path().join("data/authorized_keys"),
                root_keys: dir.path().join("root/.ssh/authorized_keys"),
                off_marker: dir.path().join("data/state/mestro/ssh-off"),
                pidfile,
                record,
                ctl: ctl.display().to_string(),
                _dir: dir,
            }
        }

        fn paths(&self) -> Paths<'_> {
            Paths {
                keys: &self.keys,
                root_keys: &self.root_keys,
                off_marker: &self.off_marker,
                pidfile: &self.pidfile,
                ctl: &self.ctl,
            }
        }

        /// the verbs the ctl script saw
        fn verbs(&self) -> Vec<String> {
            std::fs::read_to_string(&self.record)
                .map(|text| text.lines().map(String::from).collect())
                .unwrap_or_default()
        }

        /// pretend dropbear is up: its pid file names this process
        fn up(&self) {
            std::fs::create_dir_all(self.pidfile.parent().unwrap()).unwrap();
            std::fs::write(&self.pidfile, std::process::id().to_string()).unwrap();
        }

        fn down(&self) {
            let _ = std::fs::remove_file(&self.pidfile);
        }

        fn mode(&self, path: &Path) -> u32 {
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777
        }
    }

    #[test]
    fn status_reports_the_switch_the_keys_and_the_unknown_lines() {
        let device = Device::new(false);
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        std::fs::write(
            &device.keys,
            format!(
                "# a hand-written line with options\n{}\n{}\n\n",
                REAL_KEY,
                key_line("ssh-rsa", &filler(9), "laptop")
            ),
        )
        .unwrap();
        device.up();
        let reported = status(&device.paths());
        assert_eq!(
            reported.keys,
            [
                KeyInfo {
                    fingerprint: REAL_FINGERPRINT.into(),
                    key_type: "ssh-ed25519".into(),
                    comment: "user@example".into(),
                },
                KeyInfo {
                    fingerprint: fingerprint(&{
                        let mut blob = (b"ssh-rsa".len() as u32).to_be_bytes().to_vec();
                        blob.extend_from_slice(b"ssh-rsa");
                        blob.extend_from_slice(&filler(9));
                        blob
                    }),
                    key_type: "ssh-rsa".into(),
                    comment: "laptop".into(),
                },
            ]
        );
        assert_eq!(reported.unknown_lines, 1, "the options line");
        assert!(reported.enabled, "no marker");
        assert!(reported.running, "the pid file names a live pid");
        // the marker flips the switch, a dead pid the running flag
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        device.down();
        let reported = status(&device.paths());
        assert!(!reported.enabled && !reported.running);
    }

    #[test]
    fn the_pid_file_of_a_dead_or_garbage_process_is_not_running() {
        let device = Device::new(false);
        std::fs::create_dir_all(device.pidfile.parent().unwrap()).unwrap();
        std::fs::write(&device.pidfile, "999999999\n").unwrap();
        assert!(!status(&device.paths()).running);
        std::fs::write(&device.pidfile, "not a pid\n").unwrap();
        assert!(!status(&device.paths()).running);
        assert!(!running(&device.paths()), "no pid file at all");
    }

    #[test]
    fn add_appends_dedupes_and_mirrors_the_root_copy() {
        let device = Device::new(false);
        let paths = device.paths();
        let added = add(&paths, &key_line("ssh-ed25519", &filler(3), "phone")).unwrap();
        assert_eq!(added.comment, "phone");
        add(&paths, &key_line("ssh-rsa", &filler(4), "")).unwrap();
        let text = std::fs::read_to_string(&device.keys).unwrap();
        assert_eq!(
            text,
            format!(
                "{}\n{}\n",
                key_line("ssh-ed25519", &filler(3), "phone"),
                key_line("ssh-rsa", &filler(4), "").trim_end()
            )
        );
        // the mirror: same bytes, 0600 in a 0700 dir
        assert_eq!(std::fs::read_to_string(&device.root_keys).unwrap(), text);
        assert_eq!(device.mode(&device.root_keys), 0o600);
        assert_eq!(device.mode(device.root_keys.parent().unwrap()), 0o700);
        // no tmp siblings anywhere
        for dir in [&device.keys, &device.root_keys] {
            let names: Vec<_> = std::fs::read_dir(dir.parent().unwrap())
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert!(!names
                .iter()
                .any(|name| name.to_string_lossy().ends_with(".tmp")));
        }
        // the same blob again is the same key, whatever the comment
        let err = add(&paths, &key_line("ssh-ed25519", &filler(3), "other")).unwrap_err();
        assert!(err.contains(&added.fingerprint), "{err}");
        assert_eq!(status(&paths).keys.len(), 2);
        // on without a daemon: every successful add tries a start
        assert_eq!(device.verbs(), ["start", "start"]);
        // off stays off: no start
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        add(&paths, &key_line("ssh-ed25519", &filler(4), "third")).unwrap();
        assert_eq!(device.verbs(), ["start", "start"]);
        // on and running: nothing to start
        std::fs::remove_file(&device.off_marker).unwrap();
        device.up();
        add(&paths, &key_line("ssh-ed25519", &filler(5), "fourth")).unwrap();
        assert_eq!(device.verbs(), ["start", "start"]);
    }

    #[test]
    fn a_bad_line_is_refused_and_touches_nothing() {
        let device = Device::new(false);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        let before = std::fs::read_to_string(&device.keys).unwrap();
        for line in [
            "ssh-dss AAAAC3NzaC1kc3MAAA user@example",
            "not a key at all",
            "ssh-ed25519 !!!! x",
        ] {
            assert!(add(&paths, line).is_err(), "{line}");
        }
        assert_eq!(std::fs::read_to_string(&device.keys).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(&device.root_keys).unwrap(),
            before,
            "a refusal mirrors nothing"
        );
    }

    #[test]
    fn remove_takes_one_key_and_keeps_the_unknown_lines() {
        let device = Device::new(false);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        add(&paths, &key_line("ssh-rsa", &filler(5), "laptop")).unwrap();
        std::fs::write(
            &device.keys,
            format!(
                "# hand-written, keep me\n{}",
                std::fs::read_to_string(&device.keys).unwrap()
            ),
        )
        .unwrap();
        remove(&paths, REAL_FINGERPRINT).unwrap();
        let text = std::fs::read_to_string(&device.keys).unwrap();
        assert_eq!(
            text,
            format!(
                "# hand-written, keep me\n{}\n",
                key_line("ssh-rsa", &filler(5), "laptop")
            )
        );
        assert_eq!(std::fs::read_to_string(&device.root_keys).unwrap(), text);
        // a fingerprint nobody has is an error, not a clobber
        assert!(remove(&paths, "SHA256:unknown").is_err());
        assert_eq!(status(&paths).keys.len(), 1);
    }

    #[test]
    fn removing_the_last_key_stops_ssh_only_while_it_is_on() {
        let device = Device::new(false);
        let paths = device.paths();
        device.up();
        add(&paths, REAL_KEY).unwrap();
        // on: the stop runs
        remove(&paths, REAL_FINGERPRINT).unwrap();
        assert_eq!(device.verbs(), ["stop"]);
        // off (the marker, no daemon): adding starts nothing,
        // removing the last key stops nothing
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        add(&paths, REAL_KEY).unwrap();
        remove(&paths, REAL_FINGERPRINT).unwrap();
        assert_eq!(device.verbs(), ["stop"]);
    }

    #[test]
    fn enable_needs_a_key_removes_the_marker_and_starts() {
        let device = Device::new(false);
        let paths = device.paths();
        // no keys: refused, the marker stays
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        assert!(enable(&paths).is_err());
        assert!(device.off_marker.exists());
        assert!(device.verbs().is_empty());
        // unknown lines are not keys
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        std::fs::write(&device.keys, "# not a key\n").unwrap();
        assert!(enable(&paths).is_err());
        // a key: the marker goes, dropbear starts
        add(&paths, REAL_KEY).unwrap();
        enable(&paths).unwrap();
        assert!(!device.off_marker.exists());
        assert_eq!(device.verbs(), ["start"]);
        // already on and running: nothing to do
        device.up();
        enable(&paths).unwrap();
        assert_eq!(device.verbs(), ["start"]);
    }

    #[test]
    fn disable_writes_the_marker_and_stops_the_running_daemon() {
        let device = Device::new(false);
        let paths = device.paths();
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        add(&paths, REAL_KEY).unwrap();
        disable(&paths).unwrap();
        assert!(device.off_marker.exists());
        assert!(device.verbs().is_empty(), "not running: no stop");
        device.up();
        disable(&paths).unwrap();
        assert_eq!(device.verbs(), ["stop"]);
        // the keys survive
        let status = status(&paths);
        assert!(!status.enabled && status.keys.len() == 1);
    }

    #[test]
    fn a_failing_ctl_command_is_the_error() {
        let device = Device::new(true);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        assert!(enable(&paths).is_err());
        // the marker is gone all the same — the next boot starts
        // SSH, the error says the start failed
        assert!(!device.off_marker.exists());
        // the keys file is written whatever the ctl does
        assert!(device.keys.exists());
    }

    #[test]
    fn enable_after_a_boot_with_ssh_off_restores_the_root_copy() {
        let device = Device::new(false);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        disable(&paths).unwrap();
        // the reboot: RAM rootfs, S02data skipped the copy
        std::fs::remove_file(&device.root_keys).unwrap();
        enable(&paths).unwrap();
        assert_eq!(
            std::fs::read_to_string(&device.root_keys).unwrap(),
            std::fs::read_to_string(&device.keys).unwrap()
        );
        assert_eq!(device.mode(&device.root_keys), 0o600);
    }

    #[test]
    fn an_unreadable_keys_file_is_refused_not_overwritten() {
        let device = Device::new(false);
        let paths = device.paths();
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        let bytes = b"# mine \xff\n".to_vec();
        std::fs::write(&device.keys, &bytes).unwrap();
        assert!(add(&paths, REAL_KEY).is_err());
        assert!(remove(&paths, REAL_FINGERPRINT).is_err());
        assert!(enable(&paths).is_err());
        assert_eq!(std::fs::read(&device.keys).unwrap(), bytes);
    }

    #[test]
    fn an_unknown_line_keeps_its_carriage_return() {
        let device = Device::new(false);
        let paths = device.paths();
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        std::fs::write(&device.keys, "from=\"10.0.0.1\" ssh-ed25519 AAAA x\r\n").unwrap();
        device.up();
        add(&paths, REAL_KEY).unwrap();
        let text = std::fs::read_to_string(&device.keys).unwrap();
        assert!(
            text.starts_with("from=\"10.0.0.1\" ssh-ed25519 AAAA x\r\n"),
            "{text:?}"
        );
    }

    #[test]
    fn concurrent_removals_leave_no_revoked_key_in_the_root_copy() {
        let device = Device::new(false);
        device.up();
        let lines: Vec<String> = (10..18)
            .map(|n| key_line("ssh-ed25519", &filler(n), &format!("k{n}")))
            .collect();
        for line in &lines {
            add(&device.paths(), line).unwrap();
        }
        let fingerprints: Vec<String> = status(&device.paths())
            .keys
            .into_iter()
            .map(|key| key.fingerprint)
            .collect();
        std::thread::scope(|scope| {
            for fingerprint in fingerprints.iter().take(6) {
                let device = &device;
                scope.spawn(move || remove(&device.paths(), fingerprint).unwrap());
            }
        });
        let root = std::fs::read_to_string(&device.root_keys).unwrap();
        assert_eq!(root, std::fs::read_to_string(&device.keys).unwrap());
        assert_eq!(status(&device.paths()).keys.len(), 2);
    }

    #[test]
    fn a_stop_that_leaves_dropbear_running_is_an_error() {
        // the fake ctl says "stopped" but the pid stays alive
        let device = Device::with_stop(false, false);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        device.up();
        let err = disable(&paths).unwrap_err();
        assert!(err.contains("still running"), "{err}");
        assert!(
            device.off_marker.exists(),
            "the marker holds for the next boot"
        );
    }

    #[test]
    fn a_mirror_that_cannot_follow_takes_ssh_down() {
        let device = Device::new(false);
        let paths = device.paths();
        add(&paths, REAL_KEY).unwrap();
        add(&paths, &key_line("ssh-ed25519", &filler(7), "other")).unwrap();
        // the copy's place is taken by a directory: the mirror fails
        std::fs::remove_file(&device.root_keys).unwrap();
        std::fs::create_dir(&device.root_keys).unwrap();
        let err = remove(&paths, REAL_FINGERPRINT).unwrap_err();
        assert!(err.contains("SSH was stopped"), "{err}");
        assert_eq!(device.verbs().last().map(String::as_str), Some("stop"));
    }

    #[test]
    fn reconcile_follows_the_files() {
        let device = Device::new(false);
        let paths = device.paths();
        // keys on, no daemon: the copy follows and it starts
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        std::fs::write(&device.keys, format!("{REAL_KEY}\n")).unwrap();
        reconcile(&paths).unwrap();
        assert_eq!(device.verbs(), ["start"]);
        assert!(std::fs::read_to_string(&device.root_keys)
            .unwrap()
            .contains("user@example"));
        // the marker (a restored "off"): a running daemon goes down
        std::fs::create_dir_all(device.off_marker.parent().unwrap()).unwrap();
        std::fs::write(&device.off_marker, "").unwrap();
        device.up();
        let _ = reconcile(&paths);
        assert_eq!(device.verbs(), ["start", "stop"]);
    }

    #[test]
    fn a_hung_ctl_command_is_cut_off() {
        let device = Device::new(false);
        std::fs::write(&device.ctl, "#!/bin/sh\nsleep 30\n").unwrap();
        let started = std::time::Instant::now();
        let err = ctl_within(
            &device.paths(),
            "stop",
            std::time::Duration::from_millis(300),
        )
        .unwrap_err();
        assert!(err.contains("did not finish"), "{err}");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn reconcile_takes_ssh_down_when_the_copy_cannot_follow() {
        let device = Device::new(false);
        let paths = device.paths();
        std::fs::create_dir_all(device.keys.parent().unwrap()).unwrap();
        std::fs::write(&device.keys, format!("{REAL_KEY}\n")).unwrap();
        // the old copy cannot be replaced: its place is a directory
        std::fs::create_dir_all(&device.root_keys).unwrap();
        device.up();
        let err = reconcile(&paths).unwrap_err();
        assert!(err.contains("SSH was stopped"), "{err}");
        assert_eq!(device.verbs(), ["stop"]);
    }

    #[test]
    fn the_capability_needs_the_ctl_program() {
        let device = Device::new(false);
        assert!(available(&device.ctl));
        assert!(!available("/nonexistent/S50dropbear"));
        assert!(!available(""));
    }
}
