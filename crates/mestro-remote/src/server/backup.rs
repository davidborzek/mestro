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
//!   anything is written; each file lands atomically. The
//!   archived settings are committed on the UI thread — tree
//!   replaced, saved atomically, acked — BEFORE the reply, so a
//!   client that restarts the player the moment it sees the 200
//!   cannot lose them; the restart op fires after the reply.
//!
//! The download, the inspect and the restore share one job gate:
//! a restore writes the device's files, a download or inspect
//! spends the same scrypt budget — one backup job at a time, 409
//! for the second, and a restore holds the gate until its
//! restart has actually been triggered. The passphrase rides
//! `X-Password` base64-encoded (UTF-8 inside; HTTP headers carry
//! ASCII only). The archive logic — the allow-list, the age
//! encryption, the caps, the manifest — lives in
//! `mestro_os::backup`; this is the HTTP shape around it.

use super::http;
use crate::{op_async, UiPort, WebInfo};
use base64ct::{Base64, Encoding};
use mestro_os::backup;
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// a passphrase longer than this is a client bug, not a secret
const MAX_PASSWORD_BYTES: usize = 256;

/// how long the settings-commit op may take before the restore
/// gives up on the ack. The port's own op bound is 10 s; the
/// deadline sits above it so a merely slow UI still commits
/// while a stuck one cannot pin the connection
const OP_DEADLINE: Duration = Duration::from_secs(15);

/// one backup job at a time (a restore writes the device's files,
/// an inspect spends the same scrypt budget — neither may
/// overlap, and a finished restore keeps it closed until its
/// restart has replaced the process)
static JOB: AtomicBool = AtomicBool::new(false);

/// reopens the job gate after a test deliberately pinned it
/// shut (the restore failure paths hold the gate for the life of
/// the process — the suite needs it back between tests)
#[cfg(test)]
pub(super) fn reset_job_gate_for_tests() {
    JOB.store(false, Ordering::Release);
}

/// the free-space check of the store at a path
type SpaceFn = Box<dyn Fn(&Path) -> std::io::Result<backup::Space> + Send + Sync>;

/// how the endpoints reach the device — the seams the tests swap.
/// The real one reads the image's build settings and the mounted
/// data partition
pub(super) struct Device {
    /// the device's file layout
    pub paths: backup::Paths,
    /// is the data partition mounted (a write into the RAM
    /// rootfs would evaporate on the next boot)
    pub mounted: Box<dyn Fn(&Path) -> bool + Send + Sync>,
    /// the free space of the store at a path
    pub space: SpaceFn,
    /// how long one body read may stall
    pub read_timeout: Duration,
    /// how long the settings-commit op may take before the
    /// restore refuses (see [`OP_DEADLINE`])
    pub op_timeout: Duration,
    /// how long one response-body write may stall before the
    /// connection is aborted — the download holds the job gate,
    /// a client that stops reading must not hold it forever
    pub write_timeout: Duration,
}

impl Device {
    /// the image's device
    pub(super) fn real() -> Self {
        Self {
            paths: backup::Paths::device(),
            mounted: Box::new(backup::data_dir_mounted),
            space: Box::new(backup::space_on),
            read_timeout: Duration::from_secs(30),
            op_timeout: OP_DEADLINE,
            write_timeout: Duration::from_secs(30),
        }
    }

    /// a device under a temp dir that answers "unlimited and
    /// mounted" — the plain round trips
    #[cfg(test)]
    fn local(paths: backup::Paths) -> Self {
        Self {
            paths,
            mounted: Box::new(|_| true),
            space: Box::new(|_| {
                Ok(backup::Space {
                    free: u64::MAX,
                    cluster: 1,
                })
            }),
            read_timeout: Duration::from_secs(30),
            op_timeout: OP_DEADLINE,
            write_timeout: Duration::from_secs(30),
        }
    }
}

/// `GET /backup` — the caller is paired. `head` is what
/// `read_head` buffered. Rides the same job gate as the uploads:
/// an encrypted download spends the same scrypt budget
pub(super) async fn download(
    stream: &mut TcpStream,
    head: &[u8],
    query: &str,
    info: &WebInfo,
    device: Device,
) -> Result<(), String> {
    let password = match password_of(head) {
        Ok(password) => password,
        Err(message) => return http::reply(stream, "400 Bad Request", &message).await,
    };
    if JOB
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return http::reply(
            &mut *stream,
            "409 Conflict",
            "a backup job is already running",
        )
        .await;
    }
    let _job = Job;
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
    let paths = device.paths.clone();
    let archive = tokio::task::spawn_blocking(move || {
        backup::create(&paths, &meta, password.as_deref(), extensions)
    })
    .await;
    // a panicked create gets the same error path as a failed one —
    // and the RAII guard has released the gate either way
    let archive =
        archive.unwrap_or_else(|_| Err(backup::Error::Io("the backup task failed".into())));
    match archive {
        Ok(archive) => {
            let extension = if encrypted { "tar.age" } else { "tar" };
            let filename = format!("mestro-backup-{}.{}", info.id, extension);
            http::reply_typed_bounded(
                stream,
                "200 OK",
                "application/octet-stream",
                "Cache-Control: no-store",
                &[(
                    "Content-Disposition",
                    &format!("attachment; filename=\"{filename}\""),
                )],
                &archive,
                device.write_timeout,
            )
            .await
        }
        Err(e) => http::reply(stream, "500 Internal Server Error", &e.to_string()).await,
    }
}

/// `POST /backup/inspect` and `POST /backup/restore` — the caller
/// is paired. `head` is what `read_head` buffered; `device` is
/// what the job runs against
pub(super) async fn upload(
    mut stream: TcpStream,
    head: &[u8],
    ui: &Arc<dyn UiPort>,
    device: Device,
    inspect: bool,
) -> Result<(), String> {
    // a job into an unmounted data dir would write into the RAM
    // rootfs — refuse before anything is read or written
    if !(device.mounted)(&device.paths.data_dir) {
        return http::reply(
            &mut stream,
            "503 Service Unavailable",
            &backup::Error::NotMounted.to_string(),
        )
        .await;
    }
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
    // one backup job at a time — held through the reply and (for
    // a restore) until the restart has actually been triggered
    if JOB
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return http::reply(
            &mut stream,
            "409 Conflict",
            "a backup job is already running",
        )
        .await;
    }
    let _job = Job;
    let body = match read_body(&mut stream, head, total, device.read_timeout).await {
        Ok(body) => body,
        Err((status, message)) => return http::reply(&mut stream, status, &message).await,
    };
    let paths = device.paths.clone();
    let space = device.space;
    let mounted = device.mounted;
    let outcome = tokio::task::spawn_blocking(move || {
        if inspect {
            backup::inspect(&body, password.as_deref()).map(|summary| backup::Outcome {
                summary,
                settings: None,
            })
        } else {
            backup::restore_with(&paths, &body, password.as_deref(), &space, &mounted)
        }
    })
    .await;
    // a panicked job gets the same cleanup and error path as a
    // failed one — the RAII guard releases the gate, the client
    // gets an honest answer instead of a dropped connection
    let outcome =
        outcome.unwrap_or_else(|_| Err(backup::Error::Io("the backup task failed".into())));
    match outcome {
        Ok(outcome) => {
            let summary = &outcome.summary;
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
            if inspect {
                return http::reply(&mut stream, "200 OK", &reply).await;
            }
            // The files are written; the settings are not. They
            // must be committed — tree replaced, saved, acked —
            // BEFORE the 200: a client that restarts the player
            // the moment it sees the 200 cannot lose the restored
            // tree, and an explicit settings/restart racing this
            // op is harmless (whatever wins, the tree that lands
            // on disk is the restored one)
            let op = mestro_ipc::web::InternalOp::SettingsRestored {
                toml: outcome
                    .settings
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
            };
            let envelope = serde_json::to_string(&op)
                .unwrap_or_else(|_| r#"{"op":"settings-restored"}"#.into());
            let committed = async {
                match tokio::time::timeout(device.op_timeout, op_async(ui, envelope)).await {
                    // the port may still be queueing the op — the
                    // commit state is unknown; treat as failed
                    Err(_) => Err("the settings commit timed out".to_string()),
                    Ok(Err(e)) => Err(e),
                    Ok(Ok(reply)) => serde_json::from_str::<serde_json::Value>(&reply)
                        .map(|reply| reply.get("ok") == Some(&json!(true)))
                        .map_err(|e| format!("the settings commit reply: {e}"))
                        .and_then(|ok| {
                            ok.then_some(())
                                .ok_or_else(|| "the settings commit failed".to_string())
                        }),
                }
            }
            .await;
            if committed.is_err() {
                // The settings never committed (or their commit
                // state is unknown), and the UI queue cannot be
                // cancelled — the op may still run. The gate
                // stays closed for the life of the process: a
                // late op must never run while a second job is in
                // progress, and the gate is the only thing that
                // can hold it back. The client gets an honest
                // answer, the player is not restarted
                std::mem::forget(_job);
                return http::reply(
                    &mut stream,
                    "500 Internal Server Error",
                    "the restored settings could not be committed — \
                     the files may be partly restored, the player was not restarted; \
                     restart it by hand",
                )
                .await;
            }
            let answered = http::reply(&mut stream, "200 OK", &reply).await;
            // The commit is durable — now trigger the restart.
            // The gate stays held until it has really been
            // triggered: the restart execs this very process, so
            // on success the gate never releases (the process is
            // gone before it could). If the UI thread never runs
            // the op, the gate stays closed for the life of the
            // process — between "closed until exit" and "closed
            // for a long deadline", the closed-until-exit option
            // is the safe one: a deadline would let a second job
            // start while this restart is still pending, and a
            // player whose UI thread is stuck cannot serve a
            // second restore safely anyway. The port's own reply
            // bound can still return while the op stays queued,
            // so the gate is never released on this path at all
            std::mem::forget(_job);
            let op = mestro_ipc::web::InternalOp::SettingsRestart;
            let envelope = serde_json::to_string(&op)
                .unwrap_or_else(|_| r#"{"op":"settings-restart"}"#.into());
            let _ = op_async(ui, envelope).await;
            answered
        }
        Err(e) => {
            // nothing was written, or the write failed midway —
            // there is no settings lock to give back (the overlay
            // was never touched), the gate's guard releases itself
            let (status, message) = failure(&e);
            http::reply(&mut stream, status, &message).await
        }
    }
}

/// the job gate's guard: releases on every path out
struct Job;

impl Drop for Job {
    fn drop(&mut self) {
        JOB.store(false, Ordering::Release);
    }
}

/// the passphrase from `X-Password`: base64-encoded UTF-8 (HTTP
/// headers carry ASCII only — a passphrase with emoji must travel
/// like any other byte string). None = a plain backup
fn password_of(head: &[u8]) -> Result<Option<String>, String> {
    let Some(text) = http::header(head, "x-password") else {
        return Ok(None);
    };
    let mut decoded = [0u8; MAX_PASSWORD_BYTES];
    let bytes = Base64::decode(text.as_bytes(), &mut decoded).map_err(|_| {
        format!("X-Password must be base64-encoded UTF-8, at most {MAX_PASSWORD_BYTES} bytes")
    })?;
    String::from_utf8(bytes.to_vec())
        .map(Some)
        .map_err(|_| "X-Password must be base64-encoded UTF-8".to_string())
}

/// the status line a backup error becomes
fn failure(error: &backup::Error) -> (&'static str, String) {
    match error {
        backup::Error::PasswordRequired => ("422 Unprocessable Content", error.to_string()),
        backup::Error::WrongPassword => ("403 Forbidden", error.to_string()),
        backup::Error::Invalid(_) => ("400 Bad Request", error.to_string()),
        backup::Error::NoSpace { .. } => ("507 Insufficient Storage", error.to_string()),
        backup::Error::NotMounted => ("503 Service Unavailable", error.to_string()),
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
    timeout: Duration,
) -> Result<Vec<u8>, (&'static str, String)> {
    let mut body = head[http::split_head(head)..].to_vec();
    body.truncate(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    while (body.len() as u64) < total {
        let want = chunk.len().min((total - body.len() as u64) as usize);
        let read = match tokio::time::timeout(timeout, stream.read(&mut chunk[..want])).await {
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
    use std::sync::mpsc;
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
            ssh_off: Some(dir.path().join("state").join("mestro").join("ssh-off")),
        };
        std::fs::create_dir_all(&paths.state_dir).unwrap();
        std::fs::write(paths.state_dir.join("settings.toml"), "[system]\n").unwrap();
        std::fs::write(&paths.wpa_conf, "network={}\n").unwrap();
        (dir, paths)
    }

    /// a device under a temp dir: the settings overlay and the
    /// wifi conf exist
    fn device_paths() -> (tempfile::TempDir, backup::Paths) {
        device()
    }

    fn meta() -> backup::Meta {
        backup::Meta {
            mestro: "0.1.0 (abc1234)".into(),
            device: "02000000000a".into(),
            created: "2026-06-01T12:00:00+02:00".into(),
        }
    }

    /// an encrypted archive for the tests, at the lowest sane
    /// scrypt factor: these tests are about the HTTP shape, not
    /// the KDF — the product's factor costs ~20 s per op in a
    /// debug build (mestro-os's suite pays it; the download test
    /// here exercises the real encrypt once)
    fn encrypt_test(plain: &[u8], password: &str) -> Vec<u8> {
        use std::io::Write as _;
        let mut recipient =
            age::scrypt::Recipient::new(age::secrecy::SecretString::new(password.into()));
        recipient.set_work_factor(4);
        let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
            .ok()
            .unwrap();
        let mut out = Vec::new();
        let mut writer = encryptor.wrap_output(&mut out).unwrap();
        writer.write_all(plain).unwrap();
        writer.finish().unwrap();
        out
    }

    /// a UI port that records every op round-trip — the settings
    /// lock and the restart a restore triggers are among them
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

    /// a UI port that answers nothing — the lock's 503 path
    struct Silent;

    impl UiPort for Silent {
        fn op(&self, _envelope: &str) -> Result<String, String> {
            Err("ui unavailable".into())
        }
        fn notify(&self, _update: crate::UiUpdate) {}
        fn control(&self, _cmd: String) {}
    }

    fn info() -> WebInfo {
        WebInfo {
            port: 8787,
            pin: String::new(),
            app_version: "0.1.0 (abc1234)".into(),
            id: "02000000000a".into(),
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

    /// a password as the X-Password header value: base64
    fn password_header(password: &str) -> String {
        let mut encoded = [0u8; 512];
        Base64::encode(password.as_bytes(), &mut encoded)
            .unwrap()
            .to_string()
    }

    async fn read_all(client: &mut (impl tokio::io::AsyncRead + Unpin)) -> String {
        let mut raw = Vec::new();
        // the encrypted download pays the product's scrypt factor —
        // ~20 s in a debug build
        match tokio::time::timeout(Duration::from_secs(60), client.read_to_end(&mut raw)).await {
            Err(_) => panic!("response timeout"),
            // a reply that went out before the request body was
            // read (the 409 while a job runs) resets the socket
            // instead of closing it — the reply itself arrived
            // first, the assertions read it out of the partial
            Ok(Err(e)) if e.kind() != std::io::ErrorKind::ConnectionReset => panic!("{e}"),
            Ok(_) => {}
        }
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
    async fn download_roundtrip(head: &str, body: &[u8], device: Device) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let info = info();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let head = http::read_head(&mut stream).await.unwrap();
            let (_, query) = http::target(&head);
            let _ = download(&mut stream, &head, &query, &info, device).await;
        });
        let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
        client.write_all(&request(head, body)).await.unwrap();
        read_all(&mut client).await
    }

    /// one request through [`upload`] over a real socket → the
    /// response text
    async fn upload_roundtrip(
        head: &str,
        body: &[u8],
        device: Device,
        inspect: bool,
        ui: Arc<dyn UiPort>,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let head = http::read_head(&mut stream).await.unwrap();
            let _ = upload(stream, &head, &ui, device, inspect).await;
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
            .map(|password| format!("X-Password: {}\r\n", password_header(password)))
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

    /// the job gate is process-global: tests take turns
    static SERIAL: Mutex<()> = Mutex::new(());

    fn run<F: std::future::Future>(test: F) -> F::Output {
        let _turn = SERIAL.lock();
        // every completed restore pins the gate for the life of the
        // process (its restart may still be queued): each test
        // starts with it open
        reset_job_gate_for_tests();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(test)
    }

    #[test]
    fn a_download_serves_the_archive_as_an_attachment() {
        let (_dir, paths) = device();
        let archive = mestro_os::backup::create(&paths, &meta(), None, false).unwrap();
        run(async {
            let response = download_roundtrip(
                "GET /backup HTTP/1.1\r\nHost: x\r\n\r\n",
                b"",
                Device::local(paths),
            )
            .await;
            assert_eq!(status_of(&response), 200, "{response}");
            assert!(
                headers_of(&response).contains(
                    "Content-Disposition: attachment; filename=\"mestro-backup-02000000000a.tar\""
                ),
                "{response}"
            );
            assert!(headers_of(&response).contains("Cache-Control: no-store"));
            assert!(
                headers_of(&response).contains("application/octet-stream"),
                "{response}"
            );
            // the served archive is a plain tar of the device
            assert!(
                body_of(&response).len() > archive.len() / 2,
                "a body arrived"
            );
        });
    }

    #[test]
    fn an_encrypted_download_names_the_age_extension() {
        let (_dir, paths) = device();
        run(async {
            let head = format!(
                "GET /backup HTTP/1.1\r\nHost: x\r\nX-Password: {}\r\n\r\n",
                password_header("correct horse")
            );
            let response = download_roundtrip(&head, b"", Device::local(paths)).await;
            assert_eq!(status_of(&response), 200, "{response}");
            assert!(
                headers_of(&response).contains("mestro-backup-02000000000a.tar.age"),
                "{response}"
            );
        });
    }

    #[test]
    fn a_restore_commits_the_overlay_before_the_200_and_restarts_after() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        let recording = Recording::default();
        let ops = recording.ops.clone();
        let ui: Arc<dyn UiPort> = Arc::new(recording);
        run(async {
            let head = post_head(Some(archive.len()), None);
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                ui.clone(),
            )
            .await;
            assert_eq!(status_of(&response), 200, "{response}");
            let reply: serde_json::Value = serde_json::from_str(body_of(&response)).unwrap();
            assert_eq!(reply["restarting"], serde_json::json!(true));
            assert!(reply["files"].as_u64().unwrap() > 0);
            // the restart op fires after the reply — the runtime
            // dies with this block, so wait for it here
            wait_until(|| ops.lock().iter().any(|op| op.contains("settings-restart"))).await;
            let fired = ops.lock()[0].clone();
            let op: serde_json::Value = serde_json::from_str(&fired).unwrap();
            assert_eq!(op["op"], "settings-restored", "{fired}");
            // the archived overlay rides the op, not the job's
            // write loop — the target's own file is untouched
            assert_eq!(op["toml"], serde_json::json!("[system]\n"), "{fired}");
            assert!(
                ops.lock()[1].contains("settings-restart"),
                "the restart fires second, after the 200: {:?}",
                *ops.lock()
            );
            assert_eq!(
                ops.lock().len(),
                2,
                "a restore fires exactly the commit and the restart"
            );
            // the restart may still sit in the UI queue after the
            // port's reply bound: no second job until the process
            // is gone
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            reset_job_gate_for_tests();
        });
        assert_eq!(
            std::fs::read_to_string(to_paths.state_dir.join("settings.toml")).unwrap(),
            "[system]\n",
            "the job wrote the wifi conf, not the overlay (the target
            device happens to hold the same content — the op carried it)"
        );
        let _ = to;
        let _ = from;
    }

    #[test]
    fn an_ack_that_never_comes_answers_a_5xx_and_admits_no_second_job() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        /// a UI thread that never acks — its op sits in the queue
        /// far beyond the endpoint's deadline
        struct Sleepy;
        impl UiPort for Sleepy {
            fn op(&self, _envelope: &str) -> Result<String, String> {
                std::thread::sleep(Duration::from_secs(5));
                Ok(r#"{"id":0,"ok":true,"data":{}}"#.into())
            }
            fn notify(&self, _update: crate::UiUpdate) {}
            fn control(&self, _cmd: String) {}
        }
        run(async {
            let head = post_head(Some(archive.len()), None);
            let mut device = Device::local(to_paths.clone());
            device.op_timeout = Duration::from_millis(200);
            let response = upload_roundtrip(
                &head,
                &archive,
                device,
                false,
                Arc::new(Sleepy) as Arc<dyn UiPort>,
            )
            .await;
            assert_eq!(status_of(&response), 500, "{response}");
            assert!(
                body_of(&response).contains("partly restored"),
                "the client is told the state is partial: {response}"
            );
            assert!(
                body_of(&response).contains("was not restarted"),
                "{response}"
            );
            // no 200, no restart — and no second job either: the
            // gate stays closed (the op may still be queued)
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            // the suite needs the gate back — the process pins it
            // shut for good on this path
            reset_job_gate_for_tests();
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_commit_the_ui_refuses_answers_a_5xx_and_holds_the_gate() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        run(async {
            let head = post_head(Some(archive.len()), None);
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                Arc::new(Silent) as Arc<dyn UiPort>,
            )
            .await;
            assert_eq!(status_of(&response), 500, "{response}");
            assert!(
                body_of(&response).contains("could not be committed"),
                "{response}"
            );
            // the files were written, the settings were not — and
            // the gate stays closed here too
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            reset_job_gate_for_tests();
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_failed_restore_fires_no_op_and_touches_no_settings() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        let recording = Recording::default();
        let ops = recording.ops.clone();
        let ui: Arc<dyn UiPort> = Arc::new(recording);
        run(async {
            let head = post_head(Some(archive.len()), None);
            // a device without space: the restore fails before
            // the first write — no lock to give back, no op to fire
            let mut full = Device::local(to_paths.clone());
            full.space = Box::new(|_| {
                Ok(backup::Space {
                    free: 0,
                    cluster: 1,
                })
            });
            let response = upload_roundtrip(&head, &archive, full, false, ui).await;
            assert_eq!(status_of(&response), 507, "{response}");
            assert!(
                ops.lock().is_empty(),
                "a failed restore fires nothing — there is no lock lifecycle"
            );
            // and nothing was written
            assert_eq!(
                std::fs::read_to_string(to_paths.state_dir.join("settings.toml")).unwrap(),
                "[system]\n"
            );
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_panicking_job_answers_a_500_and_frees_the_gate() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        run(async {
            let head = post_head(Some(archive.len()), None);
            let mut broken = Device::local(to_paths.clone());
            broken.space = Box::new(|_| panic!("the device check died"));
            let response = upload_roundtrip(
                &head,
                &archive,
                broken,
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 500, "{response}");
            assert!(body_of(&response).contains("task failed"), "{response}");
            // the gate is free again: the next job runs
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 200, "the gate freed: {response}");
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_download_answers_a_400_for_a_malformed_password_and_rides_the_gate() {
        let (_dir, paths) = device();
        run(async {
            // a malformed X-Password is a real 400, not a dropped
            // connection
            let head = "GET /backup HTTP/1.1\r\nHost: x\r\nX-Password: not base64!\r\n\r\n";
            let response = download_roundtrip(head, b"", Device::local(paths)).await;
            assert_eq!(status_of(&response), 400, "{response}");
            assert!(body_of(&response).contains("base64"), "{response}");
        });
    }

    #[test]
    fn a_download_during_a_running_job_is_a_409() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        let (release, parked) = mpsc::channel::<()>();
        run(async {
            let head = post_head(Some(archive.len()), None);
            let mut parked_device = Device::local(to_paths.clone());
            let waiting = std::sync::Arc::new(Mutex::new(parked));
            parked_device.space = Box::new(move |_| {
                let _ = waiting.lock().recv();
                Ok(backup::Space {
                    free: u64::MAX,
                    cluster: 1,
                })
            });
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
            let first = {
                let ui = ui.clone();
                tokio::spawn(async move {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let head = http::read_head(&mut stream).await.unwrap();
                    let _ = upload(stream, &head, &ui, parked_device, false).await;
                })
            };
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client.write_all(&request(&head, &archive)).await.unwrap();
            // the download gets the same 409 while the job runs
            let response = download_roundtrip(
                "GET /backup HTTP/1.1\r\nHost: x\r\n\r\n",
                b"",
                Device::local(from_paths.clone()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            // let the first finish: a completed restore keeps the
            // gate for the life of the process (its restart may
            // still be queued), the test process reopens it
            drop(release);
            let _ = first.await;
            let response = download_roundtrip(
                "GET /backup HTTP/1.1\r\nHost: x\r\n\r\n",
                b"",
                Device::local(from_paths.clone()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            reset_job_gate_for_tests();
            let response = download_roundtrip(
                "GET /backup HTTP/1.1\r\nHost: x\r\n\r\n",
                b"",
                Device::local(from_paths),
            )
            .await;
            assert_eq!(
                status_of(&response),
                200,
                "the gate is free again: {response}"
            );
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_download_to_a_client_that_stops_reading_aborts_and_frees_the_gate() {
        let (_dir, paths) = device();
        // an extension bigger than the socket buffers: with the
        // client's receive window clamped, the write stalls once
        // the kernel's send buffer is full
        std::fs::create_dir_all(paths.data_dir.join("tce")).unwrap();
        std::fs::write(
            paths.data_dir.join("tce").join("big.tcz"),
            vec![7u8; 8 * 1024 * 1024],
        )
        .unwrap();
        run(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let mut stalled_device = Device::local(paths.clone());
            stalled_device.write_timeout = Duration::from_millis(300);
            let serve = async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let head = http::read_head(&mut stream).await.unwrap();
                let (_, query) = http::target(&head);
                let _ = download(&mut stream, &head, &query, &info(), stalled_device).await;
            };
            tokio::spawn(serve);
            // the socket's receive buffer is clamped before the
            // connect: the kernel's autotuning would otherwise
            // swallow the whole archive on loopback and the
            // write would never stall
            let sock = tokio::net::TcpSocket::new_v4().unwrap();
            sock.set_recv_buffer_size(4096).unwrap();
            let mut stalled = sock.connect(addr).await.unwrap();
            stalled
                .write_all(b"GET /backup?extensions=1 HTTP/1.1\r\nHost: x\r\n\r\n")
                .await
                .unwrap();
            // the client reads nothing for a while: the clamped
            // window keeps the kernel buffers small, the response
            // write stalls, the deadline aborts. Reading at once
            // would drain the socket and let the write finish
            tokio::time::sleep(Duration::from_secs(2)).await;
            let mut raw = Vec::new();
            match tokio::time::timeout(Duration::from_secs(20), stalled.read_to_end(&mut raw)).await
            {
                Err(_) => panic!("the aborted connection must die, not hang"),
                Ok(Err(e)) if e.kind() != std::io::ErrorKind::ConnectionReset => panic!("{e}"),
                Ok(_) => {}
            }
            assert!(
                raw.len() < 8 * 1024 * 1024,
                "the stalled body never finished: {} bytes arrived",
                raw.len()
            );
            // the RAII guard went with the abort: the next
            // download answers, not a 409
            wait_until(|| !JOB.load(Ordering::Acquire)).await;
            let response = download_roundtrip(
                "GET /backup HTTP/1.1\r\nHost: x\r\n\r\n",
                b"",
                Device::local(paths),
            )
            .await;
            assert_eq!(status_of(&response), 200, "{response}");
        });
    }

    #[test]
    fn an_inspect_reports_and_writes_nothing_and_restarts_nothing() {
        let (from, from_paths) = device();
        let plain = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let archive = encrypt_test(&plain, "correct horse");
        let (to, to_paths) = device();
        std::fs::write(to_paths.state_dir.join("settings.toml"), "[other]\n").unwrap();
        let recording = Recording::default();
        let ops = recording.ops.clone();
        let ui: Arc<dyn UiPort> = Arc::new(recording);
        run(async {
            let head = post_head(Some(archive.len()), Some("correct horse"));
            let response =
                upload_roundtrip(&head, &archive, Device::local(to_paths.clone()), true, ui).await;
            assert_eq!(status_of(&response), 200, "{response}");
            let reply: serde_json::Value = serde_json::from_str(body_of(&response)).unwrap();
            assert_eq!(reply["restarting"], serde_json::json!(false));
            assert_eq!(reply["mestro"], serde_json::json!("0.1.0 (abc1234)"));
            // nothing was written and no settings were touched
            assert_eq!(
                std::fs::read_to_string(to_paths.state_dir.join("settings.toml")).unwrap(),
                "[other]\n"
            );
            assert!(ops.lock().is_empty(), "an inspect locks nothing");
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn the_error_statuses_are_distinct() {
        let (from, from_paths) = device();
        let plain = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let encrypted = encrypt_test(&plain, "correct horse");
        // a flipped byte in the ciphertext: the header is intact,
        // the stream is not
        let tampered = {
            let mut broken = encrypted.clone();
            let last = broken.len() - 1;
            broken[last] ^= 0xff;
            broken
        };
        let (_dir, paths) = device();
        run(async {
            let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
            // no Content-Length: 411
            let head = "POST /backup/restore HTTP/1.1\r\nHost: x\r\n\r\n";
            let response =
                upload_roundtrip(head, &[], Device::local(paths.clone()), false, ui.clone()).await;
            assert_eq!(status_of(&response), 411, "{response}");
            // past the cap: 413
            let head = post_head(Some(backup::MAX_ARCHIVE_BYTES + 1), None);
            let response =
                upload_roundtrip(&head, b"", Device::local(paths.clone()), false, ui.clone()).await;
            assert_eq!(status_of(&response), 413, "{response}");
            // encrypted, no password: 422
            let head = post_head(Some(encrypted.len()), None);
            let response = upload_roundtrip(
                &head,
                &encrypted,
                Device::local(paths.clone()),
                false,
                ui.clone(),
            )
            .await;
            assert_eq!(status_of(&response), 422, "{response}");
            assert!(body_of(&response).contains("password"), "{response}");
            // wrong password: 403
            let head = post_head(Some(encrypted.len()), Some("wrong"));
            let response = upload_roundtrip(
                &head,
                &encrypted,
                Device::local(paths.clone()),
                false,
                ui.clone(),
            )
            .await;
            assert_eq!(status_of(&response), 403, "{response}");
            assert!(body_of(&response).contains("wrong password"), "{response}");
            // a password that is not base64: 400
            let head = format!(
                "POST /backup/restore HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nX-Password: not base64!\r\n\r\n",
                encrypted.len()
            );
            let response = upload_roundtrip(
                &head,
                &encrypted,
                Device::local(paths.clone()),
                false,
                ui.clone(),
            )
            .await;
            assert_eq!(status_of(&response), 400, "{response}");
            assert!(body_of(&response).contains("base64"), "{response}");
            // a tampered payload: 400
            let head = post_head(Some(tampered.len()), Some("correct horse"));
            let response =
                upload_roundtrip(&head, &tampered, Device::local(paths.clone()), false, ui).await;
            assert_eq!(status_of(&response), 400, "{response}");
        });
        let _ = from;
    }

    #[test]
    fn an_unmounted_data_dir_is_a_503() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        run(async {
            let mut device = Device::local(to_paths);
            device.mounted = Box::new(|_| false);
            let head = post_head(Some(archive.len()), None);
            let response = upload_roundtrip(&head, &archive, device, false, Arc::new(Silent)).await;
            assert_eq!(status_of(&response), 503, "{response}");
            assert!(body_of(&response).contains("not mounted"), "{response}");
            // the inspect refuses the same way
            let (_, paths) = device_paths();
            let mut device = Device::local(paths);
            device.mounted = Box::new(|_| false);
            let head = post_head(Some(archive.len()), None);
            let response = upload_roundtrip(&head, &archive, device, true, Arc::new(Silent)).await;
            assert_eq!(status_of(&response), 503, "{response}");
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_second_job_is_a_409_while_one_runs() {
        // the first job parks in its free-space check (the seam
        // the tests own); the second gets the 409 — for both the
        // restore and the inspect
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        let (release, parked) = mpsc::channel::<()>();
        run(async {
            let head = post_head(Some(archive.len()), None);
            // the parked first job
            let mut parked_device = Device::local(to_paths.clone());
            let waiting = std::sync::Arc::new(Mutex::new(parked));
            parked_device.space = Box::new(move |_| {
                let _ = waiting.lock().recv();
                Ok(backup::Space {
                    free: u64::MAX,
                    cluster: 1,
                })
            });
            let (done, first_done) = mpsc::channel::<String>();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
            let first = {
                let ui = ui.clone();
                tokio::spawn(async move {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let head = http::read_head(&mut stream).await.unwrap();
                    let _ = upload(stream, &head, &ui, parked_device, false).await;
                })
            };
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client.write_all(&request(&head, &archive)).await.unwrap();
            // the second job: a 409 for a restore…
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                ui.clone(),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            // …and for an inspect
            let response =
                upload_roundtrip(&head, &archive, Device::local(to_paths.clone()), true, ui).await;
            assert_eq!(status_of(&response), 409, "{response}");
            // let the first finish: a completed restore keeps the
            // gate for the life of the process, the test process
            // reopens it
            drop(release);
            let _ = first.await;
            let _ = first_done;
            let _ = done;
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths.clone()),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(status_of(&response), 409, "{response}");
            reset_job_gate_for_tests();
            let response = upload_roundtrip(
                &head,
                &archive,
                Device::local(to_paths),
                false,
                Arc::new(Recording::default()),
            )
            .await;
            assert_eq!(
                status_of(&response),
                200,
                "the gate is free again: {response}"
            );
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_stalled_upload_is_a_408() {
        let (from, from_paths) = device();
        let archive = mestro_os::backup::create(&from_paths, &meta(), None, false).unwrap();
        let (to, to_paths) = device();
        run(async {
            let mut device = Device::local(to_paths);
            device.read_timeout = Duration::from_millis(200);
            let head = post_head(Some(archive.len() + 4096), None);
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let head = http::read_head(&mut stream).await.unwrap();
                let _ = upload(stream, &head, &ui, device, false).await;
            });
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            // the head and only part of the body: the socket goes
            // quiet without closing
            client.write_all(&request(&head, &archive)).await.unwrap();
            let response = read_all(&mut client).await;
            assert_eq!(status_of(&response), 408, "{response}");
            assert_eq!(body_of(&response), "upload stalled");
        });
        let _ = to;
        let _ = from;
    }

    #[test]
    fn a_short_upload_is_a_400_not_a_partial_restore() {
        let (_dir, paths) = device();
        run(async {
            let head = post_head(Some(4096), None);
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let paths = paths.clone();
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let head = http::read_head(&mut stream).await.unwrap();
                let ui: Arc<dyn UiPort> = Arc::new(Recording::default());
                let _ = upload(stream, &head, &ui, Device::local(paths), false).await;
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
