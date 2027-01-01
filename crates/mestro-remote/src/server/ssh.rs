//! The SSH ops (paired only): `status`/`add`/`remove`/`enable`/
//! `disable` of the authorized keys on the data partition plus
//! dropbear's on/off. Without the `ssh` feature every op answers
//! "ssh not available". The work is blocking (file writes, an init
//! script) — it runs on the blocking pool, never on the async
//! worker, and never on the UI thread: no ssh op touches UI state.

use super::http::json;
use mestro_ipc::web::{Response, SshOp};

pub(super) async fn handle(id: u64, action: SshOp) -> String {
    let outcome = tokio::task::spawn_blocking(move || run(action))
        .await
        .map_err(|_| "blocking pool gone".to_string())
        .and_then(|result| result);
    match outcome {
        Ok(data) => json(&Response::ok(id, data)),
        Err(e) => json(&Response::err(id, e)),
    }
}

/// the capability hello reports: built in and the ctl command to
/// start and stop dropbear
pub(super) fn capable() -> bool {
    #[cfg(feature = "ssh")]
    {
        mestro_os::ssh::available(mestro_os::ssh::CTL)
    }
    #[cfg(not(feature = "ssh"))]
    {
        false
    }
}

#[cfg(feature = "ssh")]
fn run(action: SshOp) -> Result<serde_json::Value, String> {
    run_in(&mestro_os::ssh::device_paths(), action)
}

#[cfg(feature = "ssh")]
fn run_in(paths: &mestro_os::ssh::Paths, action: SshOp) -> Result<serde_json::Value, String> {
    use mestro_os::ssh;
    use serde_json::json;
    if !ssh::available(paths.ctl) {
        return Err("ssh not available".into());
    }
    match action {
        SshOp::Status => {
            let status = ssh::status(paths);
            Ok(json!({
                "enabled": status.enabled,
                "running": status.running,
                "keys": status
                    .keys
                    .iter()
                    .map(|key| json!({
                        "fingerprint": key.fingerprint,
                        "type": key.key_type,
                        "comment": key.comment,
                    }))
                    .collect::<Vec<_>>(),
                "unknown_lines": status.unknown_lines,
            }))
        }
        SshOp::Add { key } => {
            let added = ssh::add(paths, &key)?;
            Ok(json!({
                "fingerprint": added.fingerprint,
                "type": added.key_type,
                "comment": added.comment,
            }))
        }
        SshOp::Remove { fingerprint } => {
            ssh::remove(paths, &fingerprint)?;
            Ok(json!({ "removed": fingerprint }))
        }
        SshOp::Enable => {
            ssh::enable(paths)?;
            Ok(json!({ "enabled": true }))
        }
        SshOp::Disable => {
            ssh::disable(paths)?;
            Ok(json!({ "enabled": false }))
        }
    }
}

#[cfg(not(feature = "ssh"))]
fn run(_action: SshOp) -> Result<serde_json::Value, String> {
    Err("ssh not available".into())
}

#[cfg(test)]
#[cfg(feature = "ssh")]
mod tests {
    use super::*;

    /// a fake device: temp dirs and a ctl script that records its
    /// verbs (the os tests drive the real logic; these pin the
    /// op→reply mapping). Owned paths, borrowed per call
    fn device() -> (tempfile::TempDir, Device) {
        let dir = tempfile::tempdir().unwrap();
        let ctl = dir.path().join("S50dropbear");
        std::fs::write(&ctl, "#!/bin/sh\nexit 0\n").unwrap();
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&ctl, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let device = Device {
            keys: dir.path().join("data/authorized_keys"),
            root_keys: dir.path().join("root/.ssh/authorized_keys"),
            off_marker: dir.path().join("data/state/mestro/ssh-off"),
            pidfile: dir.path().join("run/dropbear.pid"),
            ctl: ctl.display().to_string(),
        };
        (dir, device)
    }

    struct Device {
        keys: std::path::PathBuf,
        root_keys: std::path::PathBuf,
        off_marker: std::path::PathBuf,
        pidfile: std::path::PathBuf,
        ctl: String,
    }

    impl Device {
        fn paths(&self) -> mestro_os::ssh::Paths<'_> {
            mestro_os::ssh::Paths {
                keys: &self.keys,
                root_keys: &self.root_keys,
                off_marker: &self.off_marker,
                pidfile: &self.pidfile,
                ctl: &self.ctl,
            }
        }
    }

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMEZIJWG/4W4kWu7AoyvFbhhsYVwn+JmZU7TdetExyIO user@example";

    #[test]
    fn the_ops_map_onto_the_replies() {
        let (_dir, device) = device();
        // status of a fresh device: on, empty, not running
        let data = run_in(&device.paths(), SshOp::Status).unwrap();
        assert_eq!(
            data,
            serde_json::json!({
                "enabled": true, "running": false, "keys": [], "unknown_lines": 0
            })
        );
        // add: the key's facts back
        let data = run_in(&device.paths(), SshOp::Add { key: KEY.into() }).unwrap();
        assert_eq!(data["comment"], "user@example");
        assert_eq!(data["type"], "ssh-ed25519");
        // remove: the fingerprint echoed
        let fingerprint = data["fingerprint"].as_str().unwrap().to_string();
        let data = run_in(
            &device.paths(),
            SshOp::Remove {
                fingerprint: fingerprint.clone(),
            },
        )
        .unwrap();
        assert_eq!(data["removed"], fingerprint);
        // enable without a key: the error, nothing started
        assert!(run_in(&device.paths(), SshOp::Enable).is_err());
    }

    #[test]
    fn without_the_ctl_program_nothing_is_available() {
        let (_dir, mut device) = device();
        device.ctl = "/nonexistent/S50dropbear".into();
        for action in [SshOp::Status, SshOp::Enable, SshOp::Disable] {
            assert_eq!(
                run_in(&device.paths(), action).unwrap_err(),
                "ssh not available",
                "the pairing gate answered before this — the capability decides here"
            );
        }
    }
}
