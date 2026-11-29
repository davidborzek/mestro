#![allow(clippy::unwrap_used, clippy::expect_used)]
// test harness helpers: a panic fails the test loudly, which is
// exactly what a test wants

//! The supervisor against real processes: the scripted fake plugin
//! (`tests/support/fake_plugin.rs`, a `[[bin]]` of this package)
//! behaves well or badly as its `FAKE_*` variables say. Waits are
//! real but short: every grace period is shortened through
//! [`Timings`], each test stays well under 3 s. The exact default
//! timings are asserted under paused time in the unit tests.

use mestro_ipc::command::Command;
use mestro_ipc::plugin::{ConfigValues, StateFrame};
use mestro_plugin_host::manifest::Plugin;
use mestro_plugin_host::supervisor::{PluginCommand, RunState, Supervisor, Timings};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const FAKE_PLUGIN: &str = env!("CARGO_BIN_EXE_fake-plugin");

fn quick() -> Timings {
    Timings {
        hello_timeout: Duration::from_millis(1500),
        shutdown_grace: Duration::from_millis(200),
        term_grace: Duration::from_millis(200),
        kill_wait: Duration::from_secs(1),
        backoff_base: Duration::from_millis(50),
        backoff_cap: Duration::from_millis(200),
        stable_uptime: Duration::from_secs(300),
        state_gap: Duration::from_millis(10),
        drain: Duration::from_millis(100),
    }
}

struct Fixture {
    root: tempfile::TempDir,
    sup: Supervisor,
    commands: mpsc::Receiver<PluginCommand>,
}

impl Fixture {
    fn new(timings: Timings) -> Self {
        let (tx, commands) = mpsc::channel(64);
        Self {
            root: tempfile::tempdir().unwrap(),
            sup: Supervisor::new("0.1.0", tx).with_timings(timings),
            commands,
        }
    }

    /// a plugin directory whose `run` is the fake plugin under `env`;
    /// returns the plugin and its log file
    fn plugin(&self, name: &str, env: &[(&str, &str)]) -> (Plugin, PathBuf) {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = self.root.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.toml"),
            format!("name = \"{name}\"\nversion = \"1.0.0\"\nexec = \"run\"\nprotocol = 1\n"),
        )
        .unwrap();
        let log = dir.join("fake.log");
        let mut script = String::from("#!/bin/sh\n");
        let log_value = log.to_string_lossy().into_owned();
        for (key, value) in
            std::iter::once(("FAKE_LOG", log_value.as_str())).chain(env.iter().copied())
        {
            script.push_str(&format!("export {key}={}\n", shell_quote(value)));
        }
        script.push_str(&format!("exec {}\n", shell_quote(FAKE_PLUGIN)));
        let run = dir.join("run");
        std::fs::write(&run, script).unwrap();
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
        (Plugin::load(&dir).unwrap(), log)
    }

    async fn next_command(&mut self) -> PluginCommand {
        tokio::time::timeout(Duration::from_secs(3), self.commands.recv())
            .await
            .expect("no command in time")
            .expect("the channel closed")
    }

    fn state_of(&self, name: &str) -> RunState {
        self.sup.status(name).expect("supervised").state
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

fn lines_of(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// the pids the fake logged, one per start
fn pids_of(log: &Path) -> Vec<u32> {
    lines_of(log)
        .iter()
        .filter_map(|line| line.strip_prefix("pid ")?.parse().ok())
        .collect()
}

/// a reaped process has no /proc entry (a zombie keeps one)
fn is_gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

async fn eventually(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn config(json: serde_json::Value) -> ConfigValues {
    match json {
        serde_json::Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

// --- the log, captured ------------------------------------------------

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<String>>>);

struct Capture(Captured);

struct MessageOf(String);

impl tracing::field::Visit for MessageOf {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut message = MessageOf(String::new());
        event.record(&mut message);
        self.0 .0.lock().unwrap().push(message.0);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

// --- tests ------------------------------------------------------------

#[tokio::test]
async fn handshake_then_config_and_state_then_a_command() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin(
        "knob",
        &[("FAKE_SEND", r#"{"type":"command","cmd":"next-track"}"#)],
    );
    fx.sup.set_state(StateFrame {
        powered: true,
        volume: 42,
        title: "Blue in Green".into(),
        ..StateFrame::default()
    });
    fx.sup
        .start(plugin, config(serde_json::json!({ "pin": 17 })));

    let command = fx.next_command().await;
    assert_eq!(command.plugin, "knob");
    assert_eq!(command.command, Command::NextTrack);
    eventually("hello, config and state", || lines_of(&log).len() >= 4).await;
    let seen = lines_of(&log);
    assert!(seen[1].starts_with(r#"recv {"type":"hello","protocol":1,"mestro":"0.1.0"}"#));
    assert_eq!(seen[2], r#"recv {"type":"config","values":{"pin":17}}"#);
    assert!(seen[3].starts_with(r#"recv {"type":"state","#));
    assert!(seen[3].contains(r#""title":"Blue in Green""#));
    assert_eq!(fx.state_of("knob"), RunState::Running);

    fx.sup.shutdown().await;
}

#[tokio::test]
async fn a_plugin_that_exits_is_restarted_with_backoff_and_every_corpse_is_reaped() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("crashy", &[("FAKE_EXIT_AFTER_MS", "0")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("three starts", || pids_of(&log).len() >= 3).await;
    let status = fx.sup.status("crashy").unwrap();
    assert!(status.restarts >= 2, "{status:?}");
    assert!(status.last_error.unwrap().contains("exited"));
    let pids = pids_of(&log);
    eventually("the first corpse to be reaped", || is_gone(pids[0])).await;
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn invalid_json_is_ignored_and_the_plugin_keeps_working() {
    let mut fx = Fixture::new(quick());
    let (plugin, _log) = fx.plugin(
        "messy",
        &[
            ("FAKE_PRELUDE", "not json at all\n{\"type\":"),
            (
                "FAKE_SEND",
                "{{{{\n{\"type\":\"command\",\"cmd\":\"play-pause\"}\n\u{7f}binary",
            ),
        ],
    );
    fx.sup.start(plugin, ConfigValues::new());
    assert_eq!(fx.next_command().await.command, Command::PlayPause);
    eventually("the garbage to be counted", || {
        fx.sup.status("messy").unwrap().invalid_lines >= 4
    })
    .await;
    assert_eq!(fx.state_of("messy"), RunState::Running);
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn non_control_commands_are_rejected_and_never_reach_the_receiver() {
    let mut fx = Fixture::new(quick());
    let sends = [
        r#"{"type":"command","cmd":"setting vu.skin round"}"#,
        r#"{"type":"command","cmd":"reset-setting vu.skin"}"#,
        r#"{"type":"command","cmd":"reset-all-settings"}"#,
        r#"{"type":"command","cmd":"no-such-thing"}"#,
        r#"{"type":"command","cmd":"volume-up"}"#,
    ]
    .join("\n");
    let (plugin, _log) = fx.plugin("sneaky", &[("FAKE_SEND", &sends)]);
    fx.sup.start(plugin, ConfigValues::new());
    // the control command behind the four refused ones is the first
    // that arrives
    assert_eq!(fx.next_command().await.command, Command::VolumeUp);
    assert_eq!(fx.sup.status("sneaky").unwrap().rejected_commands, 4);
    assert!(fx.commands.try_recv().is_err());
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn a_plugin_that_never_answers_hello_is_killed_and_counted() {
    let timings = Timings {
        hello_timeout: Duration::from_millis(400),
        ..quick()
    };
    let mut fx = Fixture::new(timings);
    let (plugin, log) = fx.plugin("mute", &[("FAKE_READY", "0")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("a second start", || pids_of(&log).len() >= 2).await;
    let pids = pids_of(&log);
    eventually("the hung process to be gone", || is_gone(pids[0])).await;
    let status = fx.sup.status("mute").unwrap();
    assert!(status.restarts >= 1, "{status:?}");
    assert!(status.last_error.unwrap().contains("no ready within"));
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn a_plugin_on_another_protocol_is_stopped_with_an_error() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("future", &[("FAKE_PROTOCOL", "2")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("the failure", || fx.state_of("future") == RunState::Failed).await;
    let pids = pids_of(&log);
    assert_eq!(pids.len(), 1, "not restarted");
    eventually("the process to be gone", || is_gone(pids[0])).await;
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn stderr_lines_reach_the_log_prefixed_with_the_plugin_name() {
    let captured = Captured::default();
    let _guard = tracing::subscriber::set_default(Capture(captured.clone()));
    let mut fx = Fixture::new(quick());
    let (plugin, _log) = fx.plugin("chatty", &[("FAKE_STDERR", "gpio chip not found")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("the stderr line in the log", || {
        captured
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|line| line == "plugin chatty: gpio chip not found")
    })
    .await;
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn a_plugin_that_obeys_shutdown_exits_cleanly_and_quickly() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("polite", &[]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("running", || fx.state_of("polite") == RunState::Running).await;
    let begun = Instant::now();
    fx.sup.shutdown().await;
    assert!(
        begun.elapsed() < Duration::from_millis(190),
        "{:?}",
        begun.elapsed()
    );
    assert!(lines_of(&log).contains(&"shutdown".to_string()));
    assert!(is_gone(pids_of(&log)[0]));
}

#[tokio::test]
async fn a_child_ignoring_sigterm_is_killed_after_the_grace_periods() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("stubborn", &[("FAKE_IGNORE_TERM", "1")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("running", || fx.state_of("stubborn") == RunState::Running).await;
    let begun = Instant::now();
    fx.sup.shutdown().await;
    // shutdown ignored (200 ms), SIGTERM ignored (200 ms), then SIGKILL
    assert!(
        begun.elapsed() >= Duration::from_millis(400),
        "{:?}",
        begun.elapsed()
    );
    assert!(
        begun.elapsed() < Duration::from_secs(2),
        "{:?}",
        begun.elapsed()
    );
    assert!(is_gone(pids_of(&log)[0]), "killed and reaped");
}

#[tokio::test]
async fn a_child_ignoring_shutdown_but_not_sigterm_ends_at_sigterm() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("deaf", &[("FAKE_IGNORE_SHUTDOWN", "1")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("running", || fx.state_of("deaf") == RunState::Running).await;
    let begun = Instant::now();
    fx.sup.shutdown().await;
    assert!(
        begun.elapsed() >= Duration::from_millis(200),
        "{:?}",
        begun.elapsed()
    );
    assert!(is_gone(pids_of(&log)[0]));
}

#[tokio::test]
async fn a_plugin_not_reading_stdin_neither_blocks_the_host_nor_survives_the_shutdown() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("deafmute", &[("FAKE_NO_READ", "1")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("running", || fx.state_of("deafmute") == RunState::Running).await;

    // far more than the pipe holds: the host never waits for the plugin
    let begun = Instant::now();
    for n in 0..500 {
        fx.sup.set_config(
            "deafmute",
            config(serde_json::json!({ "n": n, "pad": "x".repeat(20_000) })),
        );
        fx.sup.set_state(StateFrame {
            title: "y".repeat(20_000),
            volume: n,
            ..StateFrame::default()
        });
        tokio::task::yield_now().await;
    }
    assert!(
        begun.elapsed() < Duration::from_secs(2),
        "{:?}",
        begun.elapsed()
    );
    assert_eq!(fx.state_of("deafmute"), RunState::Running);

    fx.sup.shutdown().await;
    assert!(is_gone(pids_of(&log)[0]));
}

#[tokio::test]
async fn a_plugin_flooding_stdout_does_not_hold_the_host_or_block_itself() {
    let mut fx = Fixture::new(quick());
    let (plugin, _log) = fx.plugin(
        "flood",
        &[
            ("FAKE_FLOOD", "1"),
            (
                "FAKE_SEND_AFTER_FLOOD",
                r#"{"type":"command","cmd":"back"}"#,
            ),
        ],
    );
    fx.sup.start(plugin, ConfigValues::new());
    // 2 MiB on one line: skipped, not buffered; the line behind it counts
    assert_eq!(fx.next_command().await.command, Command::Back);
    assert_eq!(fx.sup.status("flood").unwrap().invalid_lines, 1);
    fx.sup.shutdown().await;
}

#[tokio::test]
async fn shutdown_stops_every_plugin_together() {
    let mut fx = Fixture::new(quick());
    let mut logs = Vec::new();
    for (name, env) in [
        ("one", vec![]),
        ("two", vec![]),
        ("three", vec![("FAKE_IGNORE_TERM", "1")]),
        ("four", vec![("FAKE_IGNORE_TERM", "1")]),
    ] {
        let (plugin, log) = fx.plugin(name, &env);
        fx.sup.start(plugin, ConfigValues::new());
        logs.push((name, log));
    }
    for (name, _) in &logs {
        eventually(name, || fx.state_of(name) == RunState::Running).await;
    }
    let begun = Instant::now();
    fx.sup.shutdown().await;
    // the two stubborn ones are waited for together, not one after the other
    assert!(
        begun.elapsed() < Duration::from_millis(1000),
        "{:?}",
        begun.elapsed()
    );
    for (name, log) in &logs {
        assert!(is_gone(pids_of(log)[0]), "{name} survived");
    }
}

#[tokio::test]
async fn dropping_the_supervisor_kills_the_plugins() {
    let mut fx = Fixture::new(quick());
    let (plugin, log) = fx.plugin("orphan", &[("FAKE_IGNORE_TERM", "1")]);
    fx.sup.start(plugin, ConfigValues::new());
    eventually("running", || fx.state_of("orphan") == RunState::Running).await;
    let pid = pids_of(&log)[0];
    drop(fx.sup);
    eventually("the child to be killed and reaped", || is_gone(pid)).await;
}
