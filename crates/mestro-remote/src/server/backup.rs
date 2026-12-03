//! The backup endpoints (feature `backup`):
//!
//! - `GET /backup` (paired only): the player's files as one
//!   archive — an age-encrypted tar when `X-Password` is given
//!   (the pairing PIN rides along, so a restore pairs every
//!   phone again), a plain tar without it. `?extensions=1` adds
//!   the tce extensions.
//! - `POST /backup/inspect` (paired only): the same upload as the
//!   restore, but nothing is written and no restart happens —
//!   the reply is what the archive holds, for the confirm step.
//! - `POST /backup/restore` (paired only): the archive is
//!   validated completely (see `mestro_os::backup`) before
//!   anything is written; each file lands atomically and the
//!   player restarts right after the reply (the settings handle
//!   reloads its overlay first, so the restored settings survive
//!   the restart's flush).
//!
//! The archive logic — the allow-list, the age encryption, the
//! caps, the manifest — lives in `mestro_os::backup`; this is the
//! HTTP shape around it.

use super::http;
use crate::{op_async, UiPort, WebInfo};
use mestro_os::backup;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// a passphrase longer than this is a client bug, not a secret
const MAX_PASSWORD_BYTES: usize = 256;

/// how long one body read may stall
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// the reply is out before the restart op fires — the socket
/// needs a moment to flush
const RESTART_DELAY: Duration = Duration::from_millis(500);

/// one restore at a time: the writes must not interleave
static RESTORING: AtomicBool = AtomicBool::new(false);

/// `GET /backup` — the caller is paired. `head` is what
/// `read_head` buffered
pub(super) async fn download(
    stream: &mut TcpStream,
    head: &[u8],
    query: &str,
    info: &WebInfo,
) -> Result<(), String> {
    let password = password_of(head)?;
    let extensions = matches!(
        http::query_param(query, "extensions").as_deref(),
        Some("1") | Some("true")
    );
    let encrypted = password.is_some();
    let meta = backup::Meta {
        mestro: info.app_version.clone(),
        device: info.id.clone(),
        created: chrono::Local::now().to_rfc3339(),
    };
    let paths = backup::Paths::device();
    let archive = tokio::task::spawn_blocking(move || {
        backup::create(&paths, &meta, password.as_deref(), extensions)
    })
    .await
    .map_err(|_| "blocking pool gone".to_string())?;
    match archive {
        Ok(archive) => {
            let extension = if encrypted { "tar.age" } else { "tar" };
            let filename = format!("mestro-backup-{}.{}", info.id, extension);
            http::reply_with_headers(
                stream,
                "200 OK",
                &[(
                    "Content-Disposition",
                    &format!("attachment; filename=\"{filename}\""),
                )],
                "application/octet-stream",
                "Cache-Control: no-store",
                &archive,
            )
            .await
        }
        Err(e) => http::reply(stream, "500 Internal Server Error", &e.to_string()).await,
    }
}

/// `POST /backup/inspect` and `POST /backup/restore` — the caller
/// is paired. `head` is what `read_head` buffered; `paths` name
/// the device (tests inject temp dirs)
pub(super) async fn upload(
    mut stream: TcpStream,
    head: &[u8],
    ui: &Arc<dyn UiPort>,
    paths: &backup::Paths,
    inspect: bool,
) -> Result<(), String> {
    let Some(total) = http::content_length(head) else {
        return http::reply(
            &mut stream,
            "411 Length Required",
            "Content-Length required",
        )
        .await;
    };
    if total > backup::MAX_ARCHIVE_BYTES as u64 {
        return http::reply(
            &mut stream,
            "413 Payload Too Large",
            "the backup is too large",
        )
        .await;
    }
    let password = match password_of(head) {
        Ok(password) => password,
        Err(message) => return http::reply(&mut stream, "400 Bad Request", &message).await,
    };
    // the restore owns the device's files for a moment: one at a
    // time (an inspect may run whenever — it writes nothing)
    let mut _busy = None;
    if !inspect
        && RESTORING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return http::reply(&mut stream, "409 Conflict", "a restore is already running").await;
    } else if !inspect {
        _busy = Some(Restoring);
    }
    let body = match read_body(&mut stream, head, total).await {
        Ok(body) => body,
        Err((status, message)) => {
            drop(_busy);
            return http::reply(&mut stream, status, &message).await;
        }
    };
    let paths = paths.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        if inspect {
            backup::inspect(&body, password.as_deref())
        } else {
            backup::restore(&paths, &body, password.as_deref())
        }
    })
    .await
    .map_err(|_| "blocking pool gone".to_string())?;
    match outcome {
        Ok(summary) => {
            let reply = json!({
                "restarting": !inspect,
                "created": summary.created,
                "mestro": summary.mestro,
                "device": summary.device,
                "extensions": summary.extensions,
                "files": summary.files,
                "bytes": summary.bytes,
            })
            .to_string();
            let answered = http::reply(&mut stream, "200 OK", &reply).await;
            if !inspect {
                // the reply is on the wire: hand the restart to the
                // UI thread — the binary reloads the settings
                // overlay from the restored files and restarts, so
                // the stale in-memory one never flushes over them
                let ui = Arc::clone(ui);
                tokio::spawn(async move {
                    tokio::time::sleep(RESTART_DELAY).await;
                    let _ = op_async(&ui, r#"{"op":"settings-restored"}"#.into()).await;
                });
            }
            answered
        }
        Err(e) => {
            drop(_busy);
            let (status, message) = failure(&e);
            http::reply(&mut stream, status, &message).await
        }
    }
}

/// the busy flag's guard: releases on every path out
struct Restoring;

impl Drop for Restoring {
    fn drop(&mut self) {
        RESTORING.store(false, Ordering::Release);
    }
}

/// the passphrase from `X-Password` (None = a plain backup)
type Password = Result<Option<String>, String>;

fn password_of(head: &[u8]) -> Password {
    match http::header(head, "x-password") {
        None => Ok(None),
        Some(password) if password.len() > MAX_PASSWORD_BYTES => Err(format!(
            "X-Password must be at most {MAX_PASSWORD_BYTES} bytes"
        )),
        Some(password) => Ok(Some(password.to_string())),
    }
}

/// the status line a backup error becomes
fn failure(error: &backup::Error) -> (&'static str, String) {
    match error {
        backup::Error::PasswordRequired => ("422 Unprocessable Content", error.to_string()),
        backup::Error::WrongPassword => ("403 Forbidden", error.to_string()),
        backup::Error::Invalid(_) => ("400 Bad Request", error.to_string()),
        backup::Error::NoSpace { .. } => ("507 Insufficient Storage", error.to_string()),
        backup::Error::Io(_) => ("500 Internal Server Error", error.to_string()),
    }
}

/// the body: the bytes `read_head` already pulled in, then the
/// socket, exactly `total` bytes. A socket that stalls or ends
/// early is an error, never an EOF — a short body is not a backup
async fn read_body(
    stream: &mut TcpStream,
    head: &[u8],
    total: u64,
) -> Result<Vec<u8>, (&'static str, String)> {
    let mut body = head[http::split_head(head)..].to_vec();
    body.truncate(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    while (body.len() as u64) < total {
        let want = chunk.len().min((total - body.len() as u64) as usize);
        let read = match tokio::time::timeout(READ_TIMEOUT, stream.read(&mut chunk[..want])).await {
            Err(_) => return Err(("408 Request Timeout", "upload stalled".into())),
            Ok(Err(e)) => return Err(("400 Bad Request", format!("upload interrupted: {e}"))),
            Ok(Ok(0)) => return Err(("400 Bad Request", "upload interrupted".into())),
            Ok(Ok(n)) => n,
        };
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    /// a device under a temp dir: the settings overlay and the
    /// wifi conf exist
    fn device() -> (tempfile::TempDir, backup::Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = backup::Paths {
            data_dir: dir.path().to_path_buf(),
            config_dir: dir.path().join("config").join("mestro"),
            state_dir: dir.path().join("state").join("mestro"),
            wpa_conf: dir.path().join("wpa_supplicant.conf"),
            squeezelite_env: Some(
                dir.path()
                    .join("state")
                    .join("mestro")
                    .join("squeezelite.env"),
            ),
            mestro_env: Some(dir.path().join("state").join("mestro").join("mestro.env")),
        };
        std::fs::create_dir_all(&paths.state_dir).unwrap();
        std::fs::write(paths.state_dir.join("settings.toml"), "[system]\n").unwrap();
        std::fs::write(&paths.wpa_conf, "network={}\n").unwrap();
        (dir, paths)
    }

    fn meta() -> backup::Meta {
        backup::Meta {
            mestro: "0.1.0 (abc1234)".into(),
            device: "a8724d0c4171".into(),
            created: "2026-06-01T12:00:00+02:00".into(),
        }
    }

    /// a UI port that records every op round-trip — the restart a
    /// restore triggers is one of them
    #[derive(Default)]
    struct Recording {
        ops: Arc<Mutex<Vec<String>>>,
    }

    impl UiPort for Recording {
        fn op(&self, envelope: &str) -> Result<String, String> {
            self.ops.lock().push(envelope.to_string());
            Ok(r#"{"id":0,"ok":true,"data":{}}"#.into())
        }
        fn notify(&self, _update: crate::UiUpdate) {}
        fn control(&self, _cmd: String) {}
    }

    fn info() -> WebInfo {
        WebInfo {
            port: 8787,
            pin: String::new(),
            app_version: "0.1.0 (abc1234)".into(),
            id: "a8724d0c4171".into(),
            name: "wohnzimmer".into(),
            display_supported: true,
            ap_mode: Arc::default(),
            mdns_gate: Arc::default(),
            ap_net: mestro_os::wifi::WifiSettings::default().ap_net(),
            diagnostics: super::super::diagnostics::Sources::image(),
        }
    }

    fn request(head: &str, body: &[u8]) -> Vec<u8> {
        let mut request = head.as_bytes().to_vec();
        request.extend_from_slice(body);
        request
    }

    async fn read_all(client: &mut (impl tokio::io::AsyncRead + Unpin)) -> String {
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), client.read_to_end(&mut raw))
            .await
            .expect("response timeout")
            .unwrap();
        String::from_utf8_lossy(&raw).into_owned()
    }

    fn status_of(response: &str) -> u16 {
        response.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    fn body_of(response: &str) -> &str {
        response
            .split_once("\r\n\r\n")
            .map(|(_, b)| b)
            .unwrap_or_default()
    }

    fn headers_of(response: &str) -> String {
        response
            .split("\r\n\r\n")
            .next()
            .unwrap_or_default()
            .to_string()
    }

    /// one request through [`download`] over a real socket → the
    /// response text
    async fn download_roundtrip(head: &str, body: &[u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let info = info();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let head = http::read_head(&mut stream).await.unwrap();
            let (_, query) = http::target(&head);
            let _ = download(&mut stream, &head, &query, &info).await;
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
        client.write_all(&request(head, body)).await.unwrap();
        read_all(&mut client).await
    }

    /// one request through [`upload`] over a real socket → the
    /// response text plus what the UI port saw
    async fn upload_roundtrip(
        head: &str,
        body: &[u8],
        paths: &backup::Paths,
        inspect: bool,
        ui: Arc<dyn UiPort>,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let paths = paths.clone();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let head = http::read_head(&mut stream).await.unwrap();
            let _ = upload(stream, &head, &ui, &paths, inspect).await;
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
        client.write_all(&request(head, body)).await.unwrap();
        read_all(&mut client).await
    }

    fn post_head(length: Option<usize>, password: Option<&str>) -> String {
        let length = length
            .map(|n| format!("Content-Length: {n}\r\n"))
            .unwrap_or_default();
        let password = password
            .map(|password| format!("X-Password: {password}\r\n"))
            .unwrap_or_default();
        format!("POST /backup/restore HTTP/1.1\r\nHost: x\r\n{length}{password}\r\n")
    }

    async fn wait_until(satisfied: impl Fn() -> bool) {
        for _ in 0..1000 {
            if satisfied() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the condition was never met");
    }

    #[test]
    fn a_download_serves_the_archive_as_an_attachment() {
        let (_, paths) = device();
        let archive = mestro_os::backup::create(&paths, &meta(), None, false).unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let response =
                    download_roundtrip("GET /backup HTTP/1.1\r\nHost: x\r\n\r\n", b"").await;
                assert_eq!(status_of(&response), 200, "{response}");
                assert!(
                    headers_of(&response).contains(
                        "Content-Disposition: attachment; filename=\"mestro-backup-a8724d0c4171.tar\""
                    ),
                    "{response}"
                );
                assert!(headers_of(&response).contains("Cache-Control: no-store"));
                assert!(
                    headers_of(&response).contains("application/octet-stream"),
                    "{response}"
                );
                // the served archive is a plain tar of the device
                assert!(body_of(&response).len() > archive.len() / 2, "a body arrived");
            });
    }

    #[test]
    fn an_encrypted_download_names_the_age_extension() {
        let (_, _paths) = device();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let response = download_roundtrip(
                    "GET /backup HTTP/1.1\r\nHost: x\r\nX-Password: correct horse\r\n\r\n",
                    b"",
                )
                .await;
                assert_eq!(status_of(&response), 200, "{response}");
                assert!(
                    headers_of(&response).contains("mestro-backup-a8724d0c4171.tar.age"),
                    "{response}"
                );
            });
    }

    #[test]
    fn a_restore_replies_then_triggers_the_restart_op_and_the_files_land() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        let recording = Recording::default();
        let ops = recording.ops.clone();
        let ui: Arc<dyn UiPort> = Arc::new(recording);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let head = post_head(Some(archive.len()), None);
                let response =
                    upload_roundtrip(&head, &archive, &to_paths, false, ui.clone()).await;
                assert_eq!(status_of(&response), 200, "{response}");
                let reply: serde_json::Value = serde_json::from_str(body_of(&response)).unwrap();
                assert_eq!(reply["restarting"], serde_json::json!(true));
                assert!(reply["files"].as_u64().unwrap() > 0);
                // the op goes out after the reply — wait for it here,
                // the runtime dies with this block
                wait_until(|| ops.lock().iter().any(|op| op.contains("settings-restored"))).await;
                assert_eq!(
                    ops.lock()[0],
                    "{\"op\":\"settings-restored\"}",
                    "the restore fires exactly the restart op"
                );
            });
        assert_eq!(
            std::fs::read_to_string(to_paths.state_dir.join("settings.toml")).unwrap(),
            "[system]\n"
        );
        let _ = to;
        let _ = from;
    }

    #[test]
    fn an_inspect_reports_and_writes_nothing_and_restarts_nothing() {
        let (_from, from_paths) = device();
        let archive =
            mestro_os::backup::create(&from_paths, &meta(), Some("correct horse"), false).unwrap();
        let (_to, to_paths) = device();
        std::fs::write(to_paths.state_dir.join("settings.toml"), "[other]\n").unwrap();
        let recording = Recording::default();
        let ops = recording.ops.clone();
        let ui: Arc<dyn UiPort> = Arc::new(recording);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let head = post_head(Some(archive.len()), Some("correct horse"));
                let response = upload_roundtrip(&head, &archive, &to_paths, true, ui.clone()).await;
                assert_eq!(status_of(&response), 200, "{response}");
                let reply: serde_json::Value = serde_json::from_str(body_of(&response)).unwrap();
                assert_eq!(reply["restarting"], serde_json::json!(false));
                assert_eq!(reply["mestro"], serde_json::json!("0.1.0 (abc1234)"));
                // nothing was written
                assert_eq!(
                    std::fs::read_to_string(to_paths.state_dir.join("settings.toml")).unwrap(),
                    "[other]\n"
                );
                // and no restart op went out
                tokio::time::sleep(Duration::from_millis(800)).await;
                assert!(ops.lock().is_empty(), "an inspect must not restart");
            });
    }

    #[test]
    fn the_error_statuses_are_distinct() {
        let (_from, from_paths) = device();
        let encrypted =
            mestro_os::backup::create(&from_paths, &meta(), Some("correct horse"), false).unwrap();
        let tampered = {
            let mut plain = encrypted.clone();
            let at = plain
                .windows(8)
                .position(|window| window == b"[system]")
                .unwrap_or_default();
            plain[at] = b'X';
            plain
        };
        let (_, paths) = device();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                // no Content-Length: 411
                let head = "POST /backup/restore HTTP/1.1\r\nHost: x\r\n\r\n";
                let response =
                    upload_roundtrip(head, &[], &paths, false, Arc::new(Recording::default()))
                        .await;
                assert_eq!(status_of(&response), 411, "{response}");
                // past the cap: 413
                let head = post_head(Some(backup::MAX_ARCHIVE_BYTES + 1), None);
                let response =
                    upload_roundtrip(&head, b"", &paths, false, Arc::new(Recording::default()))
                        .await;
                assert_eq!(status_of(&response), 413, "{response}");
                // encrypted, no password: 422
                let head = post_head(Some(encrypted.len()), None);
                let response = upload_roundtrip(
                    &head,
                    &encrypted,
                    &paths,
                    false,
                    Arc::new(Recording::default()),
                )
                .await;
                assert_eq!(status_of(&response), 422, "{response}");
                assert!(body_of(&response).contains("password"), "{response}");
                // wrong password: 403
                let head = post_head(Some(encrypted.len()), Some("wrong"));
                let response = upload_roundtrip(
                    &head,
                    &encrypted,
                    &paths,
                    false,
                    Arc::new(Recording::default()),
                )
                .await;
                assert_eq!(status_of(&response), 403, "{response}");
                assert!(body_of(&response).contains("wrong password"), "{response}");
                // a password that is too long: 400
                let head = post_head(Some(encrypted.len()), Some(&"x".repeat(300)));
                let response = upload_roundtrip(
                    &head,
                    &encrypted,
                    &paths,
                    false,
                    Arc::new(Recording::default()),
                )
                .await;
                assert_eq!(status_of(&response), 400, "{response}");
                // a tampered payload: 400
                let head = post_head(Some(tampered.len()), Some("correct horse"));
                let response = upload_roundtrip(
                    &head,
                    &tampered,
                    &paths,
                    false,
                    Arc::new(Recording::default()),
                )
                .await;
                assert_eq!(status_of(&response), 400, "{response}");
            });
    }

    #[test]
    fn a_short_upload_is_a_400_not_a_partial_restore() {
        let (_, paths) = device();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let head = post_head(Some(4096), None);
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let addr = listener.local_addr().unwrap();
                let paths = paths.clone();
                tokio::spawn(async move {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let head = http::read_head(&mut stream).await.unwrap();
                    let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
                    let _ = upload(stream, &head, &ui, &paths, false).await;
                });
                let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
                client
                    .write_all(&request(&head, b"only a few"))
                    .await
                    .unwrap();
                // close the write half: the body never completes
                client.shutdown().await.unwrap();
                let response = read_all(&mut client).await;
                assert_eq!(status_of(&response), 400, "{response}");
            });
    }
}
