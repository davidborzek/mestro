//! The supervisor's timing and flow rules against in-memory fake
//! processes under paused time: the test plays the plugin by hand
//! ([`FakePlugin`]) and the clock only moves when everything is
//! idle or the test advances it. The real-process behavior is in
//! `tests/supervisor.rs`.

use super::*;
use crate::manifest::Manifest;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{duplex, AsyncBufReadExt as _, DuplexStream};

// --- the fake process ----------------------------------------------

/// the plugin's side of one launch
struct FakePlugin {
    /// what the host wrote to the plugin's stdin
    stdin: BufReader<DuplexStream>,
    /// the plugin's stdout, towards the host
    stdout: DuplexStream,
    stderr: DuplexStream,
    exit: oneshot::Sender<String>,
    signals: mpsc::UnboundedReceiver<Signal>,
    launched: Instant,
}

impl FakePlugin {
    /// the next line the host wrote, parsed
    async fn next_message(&mut self) -> HostMessage {
        let mut line = String::new();
        let read = self.stdin.read_line(&mut line).await.unwrap();
        assert!(read > 0, "the host closed stdin");
        HostMessage::parse_line(&line).unwrap()
    }

    /// messages until one satisfies `want`
    async fn message_where(&mut self, want: impl Fn(&HostMessage) -> bool) -> HostMessage {
        loop {
            let message = self.next_message().await;
            if want(&message) {
                return message;
            }
        }
    }

    /// everything the host still sends within `quiet` (virtual time)
    async fn drain(&mut self, quiet: Duration) -> Vec<HostMessage> {
        let mut seen = Vec::new();
        while let Ok(message) = tokio::time::timeout(quiet, self.next_message()).await {
            seen.push(message);
        }
        seen
    }

    async fn say(&mut self, line: &str) {
        self.stdout.write_all(line.as_bytes()).await.unwrap();
        self.stdout.write_all(b"\n").await.unwrap();
    }

    async fn ready(&mut self) {
        self.say(r#"{"type":"ready","protocol":1}"#).await;
    }

    async fn command(&mut self, cmd: &str) {
        self.say(&format!(r#"{{"type":"command","cmd":"{cmd}"}}"#))
            .await;
    }

    /// the process ends: its pipes close and the exit is reported
    fn die(self, how: &str) {
        let _ = self.exit.send(how.to_string());
    }

    async fn signal(&mut self) -> Signal {
        tokio::time::timeout(Duration::from_secs(30), self.signals.recv())
            .await
            .expect("no signal in time")
            .expect("the signal channel closed")
    }
}

struct FakeLauncher {
    launched: mpsc::UnboundedSender<FakePlugin>,
    /// the stdin pipe's capacity
    capacity: usize,
    /// launches that fail before one succeeds
    failures: AtomicUsize,
}

impl Launch for FakeLauncher {
    fn launch(&self, _plugin: &Plugin) -> std::io::Result<Process> {
        if self
            .failures
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return Err(std::io::Error::other("no such file"));
        }
        let (host_stdin, plugin_stdin) = duplex(self.capacity);
        let (plugin_stdout, host_stdout) = duplex(64 * 1024);
        let (plugin_stderr, host_stderr) = duplex(64 * 1024);
        let (exit_tx, exit) = oneshot::channel();
        let (signals, signal_rx) = mpsc::unbounded_channel();
        let _ = self.launched.send(FakePlugin {
            stdin: BufReader::new(plugin_stdin),
            stdout: plugin_stdout,
            stderr: plugin_stderr,
            exit: exit_tx,
            signals: signal_rx,
            launched: Instant::now(),
        });
        Ok(Process {
            stdin: Box::new(host_stdin),
            stdout: Box::new(host_stdout),
            stderr: Box::new(host_stderr),
            exit,
            signals,
        })
    }
}

// --- the harness ---------------------------------------------------

struct Harness {
    sup: Supervisor,
    plugins: mpsc::UnboundedReceiver<FakePlugin>,
    commands: mpsc::Receiver<PluginCommand>,
    launcher: Arc<FakeLauncher>,
}

fn harness_with(timings: Timings, stdin_capacity: usize, command_queue: usize) -> Harness {
    let (launched, plugins) = mpsc::unbounded_channel();
    let (command_tx, commands) = mpsc::channel(command_queue);
    let launcher = Arc::new(FakeLauncher {
        launched,
        capacity: stdin_capacity,
        failures: AtomicUsize::new(0),
    });
    let sup = Supervisor::new("0.1.0", command_tx)
        .with_timings(timings)
        .with_launcher(launcher.clone());
    Harness {
        sup,
        plugins,
        commands,
        launcher,
    }
}

fn harness() -> Harness {
    harness_with(Timings::default(), 64 * 1024, 16)
}

impl Harness {
    async fn next_launch(&mut self) -> FakePlugin {
        tokio::time::timeout(Duration::from_secs(300), self.plugins.recv())
            .await
            .expect("no launch in time")
            .expect("the launcher is gone")
    }

    /// a launched plugin that finished its handshake
    async fn next_ready_launch(&mut self) -> FakePlugin {
        let mut plugin = self.next_launch().await;
        plugin.ready().await;
        plugin
    }

    fn received_commands(&mut self) -> Vec<Command> {
        std::iter::from_fn(|| self.commands.try_recv().ok())
            .map(|sent| sent.command)
            .collect()
    }
}

fn plugin(name: &str) -> Plugin {
    Plugin {
        dir: PathBuf::from("/plugins").join(name),
        manifest: Manifest {
            name: name.to_string(),
            version: "1.0.0".into(),
            description: String::new(),
            exec: "run".into(),
            protocol: PROTOCOL,
            devices: Vec::new(),
            settings: Vec::new(),
        },
    }
}

fn values(json: serde_json::Value) -> ConfigValues {
    match json {
        serde_json::Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

fn frame(title: &str) -> StateFrame {
    StateFrame {
        powered: true,
        title: title.to_string(),
        ..StateFrame::default()
    }
}

/// let every ready task run
async fn settle() {
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
}

fn status_of(h: &Harness, name: &str) -> PluginStatus {
    h.sup.status(name).expect("the plugin is supervised")
}

// --- captured log ---------------------------------------------------

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<(tracing::Level, String)>>>);

impl Captured {
    /// every message starting with `prefix`
    fn starting(&self, prefix: &str) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, message)| message.starts_with(prefix))
            .map(|(_, message)| message.clone())
            .collect()
    }

    fn containing(&self, needle: &str) -> Vec<(tracing::Level, String)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, message)| message.contains(needle))
            .cloned()
            .collect()
    }
}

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
        self.0
             .0
            .lock()
            .unwrap()
            .push((*event.metadata().level(), message.0));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// capture this thread's log until the guard drops
fn capture_log() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let guard = tracing::subscriber::set_default(Capture(captured.clone()));
    (captured, guard)
}

// --- handshake and message flow -------------------------------------

#[tokio::test(start_paused = true)]
async fn hello_comes_first_then_config_then_state_after_ready() {
    let mut h = harness();
    h.sup.set_state(frame("Blue in Green"));
    h.sup
        .start(plugin("amp"), values(serde_json::json!({ "pin": 17 })));
    let mut p = h.next_launch().await;

    assert_eq!(
        p.next_message().await,
        HostMessage::Hello {
            protocol: PROTOCOL,
            mestro: "0.1.0".into()
        }
    );
    // nothing else goes out before the plugin answered
    assert!(p.drain(Duration::from_secs(1)).await.is_empty());
    assert_eq!(status_of(&h, "amp").state, RunState::Starting);

    p.ready().await;
    assert_eq!(
        p.next_message().await,
        HostMessage::Config {
            values: values(serde_json::json!({ "pin": 17 }))
        }
    );
    assert_eq!(
        p.next_message().await,
        HostMessage::State(frame("Blue in Green"))
    );
    assert_eq!(status_of(&h, "amp").state, RunState::Running);
}

#[tokio::test(start_paused = true)]
async fn a_config_change_reaches_the_running_plugin() {
    let mut h = harness();
    h.sup
        .start(plugin("amp"), values(serde_json::json!({ "pin": 17 })));
    let mut p = h.next_ready_launch().await;
    p.message_where(|m| matches!(m, HostMessage::Config { .. }))
        .await;

    h.sup
        .set_config("amp", values(serde_json::json!({ "pin": 22 })));
    assert_eq!(
        p.next_message().await,
        HostMessage::Config {
            values: values(serde_json::json!({ "pin": 22 }))
        }
    );
    // starting a plugin that already runs only updates its config
    h.sup
        .start(plugin("amp"), values(serde_json::json!({ "pin": 23 })));
    assert_eq!(
        p.next_message().await,
        HostMessage::Config {
            values: values(serde_json::json!({ "pin": 23 }))
        }
    );
    assert!(h.plugins.try_recv().is_err(), "no second process");
}

#[tokio::test(start_paused = true)]
async fn state_frames_are_spaced_and_only_the_latest_goes_out() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    p.message_where(|m| matches!(m, HostMessage::Config { .. }))
        .await;

    h.sup.set_state(frame("A"));
    assert_eq!(p.next_message().await, HostMessage::State(frame("A")));
    let first = Instant::now();
    h.sup.set_state(frame("B"));
    h.sup.set_state(frame("C"));
    assert_eq!(p.next_message().await, HostMessage::State(frame("C")));
    assert!(first.elapsed() >= Duration::from_millis(100));
    assert!(
        p.drain(Duration::from_secs(1)).await.is_empty(),
        "B is gone"
    );
}

#[tokio::test(start_paused = true)]
async fn an_unchanged_state_is_not_sent_again() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    h.sup.set_state(frame("A"));
    p.message_where(|m| matches!(m, HostMessage::State(_)))
        .await;
    h.sup.set_state(frame("A"));
    assert!(p.drain(Duration::from_secs(1)).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_restarted_plugin_gets_config_and_state_again() {
    let mut h = harness();
    h.sup.set_state(frame("A"));
    h.sup
        .start(plugin("amp"), values(serde_json::json!({ "pin": 17 })));
    let mut first = h.next_ready_launch().await;
    first
        .message_where(|m| matches!(m, HostMessage::State(_)))
        .await;
    first.die("exit status: 1");

    let mut second = h.next_launch().await;
    assert!(matches!(
        second.next_message().await,
        HostMessage::Hello { .. }
    ));
    second.ready().await;
    assert!(matches!(
        second.next_message().await,
        HostMessage::Config { .. }
    ));
    assert_eq!(second.next_message().await, HostMessage::State(frame("A")));
}

// --- commands --------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn control_commands_flow_and_settings_writes_are_rejected() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;

    p.command("next-track").await;
    p.command("setting vu.skin round").await;
    p.command("reset-setting vu.skin").await;
    p.command("reset-all-settings").await;
    p.command("explode").await;
    p.command("vu-select:2").await;
    settle().await;

    assert_eq!(
        h.received_commands(),
        [Command::NextTrack, Command::VuSelect(2)]
    );
    assert_eq!(status_of(&h, "amp").rejected_commands, 4);
    let rejected = log.containing("rejected command");
    assert_eq!(rejected.len(), 4, "{rejected:?}");
    assert!(rejected.iter().all(
        |(level, message)| *level == tracing::Level::WARN && message.starts_with("plugin amp:")
    ));
}

#[tokio::test(start_paused = true)]
async fn a_command_carries_the_plugin_that_sent_it() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.sup.start(plugin("knob"), ConfigValues::new());
    let mut amp = h.next_ready_launch().await;
    let mut knob = h.next_ready_launch().await;
    knob.command("volume-up").await;
    amp.command("back").await;
    settle().await;
    let mut sent = Vec::new();
    while let Ok(command) = h.commands.try_recv() {
        sent.push((command.plugin, command.command));
    }
    sent.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        sent,
        [
            ("amp".to_string(), Command::Back),
            ("knob".to_string(), Command::VolumeUp)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_full_command_queue_drops_commands_without_blocking_the_plugin() {
    let mut h = harness_with(Timings::default(), 64 * 1024, 1);
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    for _ in 0..50 {
        p.command("next-track").await;
    }
    p.say("garbage after the flood").await;
    settle().await;
    // the reader got past the flood to the garbage line behind it
    assert_eq!(status_of(&h, "amp").invalid_lines, 1);
    assert_eq!(h.received_commands(), [Command::NextTrack]);
}

// --- garbage ---------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn invalid_lines_are_logged_and_ignored_and_the_plugin_keeps_working() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_launch().await;
    p.say("this is not json").await;
    p.say(r#"{"type":1}"#).await;
    p.say("").await;
    p.ready().await;
    p.command("next-track").await;
    settle().await;

    assert_eq!(status_of(&h, "amp").state, RunState::Running);
    assert_eq!(status_of(&h, "amp").invalid_lines, 2);
    assert_eq!(h.received_commands(), [Command::NextTrack]);
    let ignored = log.containing("ignoring a line");
    assert_eq!(ignored.len(), 2, "{ignored:?}");
    assert!(ignored
        .iter()
        .all(|(_, m)| m.starts_with("plugin amp: ignoring a line")));
    assert!(ignored.iter().any(|(_, m)| m.contains("this is not json")));
}

#[tokio::test(start_paused = true)]
async fn an_unknown_message_type_is_logged_once() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    for strength in 0..3 {
        p.say(&format!(r#"{{"type":"rumble","strength":{strength}}}"#))
            .await;
    }
    p.say(r#"{"type":"glow"}"#).await;
    settle().await;
    let unknown = log.containing("unknown type");
    assert_eq!(unknown.len(), 2, "one per type: {unknown:?}");
    assert_eq!(status_of(&h, "amp").invalid_lines, 0);
}

#[tokio::test(start_paused = true)]
async fn an_overlong_line_is_skipped_not_buffered() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let writer = tokio::spawn(async move {
        let chunk = vec![b'a'; 10_000];
        for _ in 0..20 {
            p.stdout.write_all(&chunk).await.unwrap();
        }
        p.stdout.write_all(b"\n").await.unwrap();
        p.command("next-track").await;
        p
    });
    let _p = writer.await.unwrap();
    settle().await;
    assert_eq!(status_of(&h, "amp").invalid_lines, 1);
    assert_eq!(h.received_commands(), [Command::NextTrack]);
}

#[tokio::test(start_paused = true)]
async fn a_log_flood_is_throttled() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    for n in 0..1000 {
        p.say(&format!(
            r#"{{"type":"log","level":"info","msg":"line {n}"}}"#
        ))
        .await;
    }
    settle().await;
    let logged = log.starting("plugin amp: line ");
    assert!(
        !logged.is_empty() && logged.len() <= 20,
        "{} lines got through",
        logged.len()
    );
    // the next window reports what was dropped
    tokio::time::advance(Duration::from_secs(2)).await;
    p.say(r#"{"type":"log","level":"error","msg":"later"}"#)
        .await;
    settle().await;
    assert_eq!(log.containing("log lines suppressed").len(), 1);
    assert_eq!(log.starting("plugin amp: later").len(), 1);
}

// --- the log budget ---------------------------------------------------

/// the forwarded plugin output lines in the captured log
fn output_lines(log: &Captured) -> Vec<String> {
    log.containing("L-").into_iter().map(|(_, m)| m).collect()
}

fn timings_with_budget(budget: u32) -> Timings {
    Timings {
        log_budget: budget,
        ..Timings::default()
    }
}

#[tokio::test(start_paused = true)]
async fn stdout_and_stderr_share_one_throttle() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    // the lifecycle lines (`starting`, `ready`) share the first window
    // too; let it pass so only the plugin's output is counted
    settle().await;
    tokio::time::advance(Duration::from_secs(2)).await;
    for n in 0..100 {
        p.say(&format!(
            r#"{{"type":"log","level":"info","msg":"L-out {n}"}}"#
        ))
        .await;
        p.stderr
            .write_all(format!("L-err {n}\n").as_bytes())
            .await
            .unwrap();
    }
    settle().await;
    // 20 lines per second for both readers together, not each
    assert_eq!(output_lines(&log).len(), 20);
}

#[tokio::test(start_paused = true)]
async fn forwarded_lines_are_cut_at_512_bytes() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let long = "L-".to_string() + &"ä".repeat(3000);
    p.say(&format!(
        r#"{{"type":"log","level":"info","msg":"{long}"}}"#
    ))
    .await;
    p.stderr
        .write_all(format!("{long}\n").as_bytes())
        .await
        .unwrap();
    p.say(&format!(r#"{{"type":"command","cmd":"{long}"}}"#))
        .await;
    p.say(&format!("{long} not json")).await;
    p.say(&format!(r#"{{"type":"{long}"}}"#)).await;
    settle().await;
    let lines = output_lines(&log);
    assert!(lines.len() >= 5, "{}", lines.len());
    // what the plugin sent (two bytes per ä) is cut at 512 bytes;
    // mestro's own words around it are not counted
    for line in lines {
        let from_the_plugin = line.matches('ä').count() * 2;
        assert!(
            from_the_plugin <= 512,
            "{from_the_plugin} bytes in {line:.80}"
        );
        assert!(from_the_plugin > 0 || line.contains("L-"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_repeated_ready_is_throttled_too() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    for _ in 0..1000 {
        p.ready().await;
    }
    settle().await;
    let repeats = log.containing("ready again");
    assert!(
        !repeats.is_empty() && repeats.len() <= 20,
        "{} lines",
        repeats.len()
    );
}

#[tokio::test(start_paused = true)]
async fn the_log_budget_ends_a_slow_endless_flood_across_windows() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(100), 64 * 1024, 16);
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    // 50 lines per second for a minute: the per-second throttle alone
    // would let 20 per second through, forever
    for second in 0..60 {
        for n in 0..50 {
            p.say(&format!(
                r#"{{"type":"log","level":"info","msg":"L-{second}-{n}"}}"#
            ))
            .await;
        }
        settle().await;
        tokio::time::advance(Duration::from_secs(1)).await;
    }
    settle().await;
    let forwarded = output_lines(&log).len();
    assert!(
        (80..=100).contains(&forwarded),
        "{forwarded} lines forwarded of a budget of 100"
    );
    assert_eq!(log.containing("further output suppressed").len(), 1);
    // and it stays shut
    let before = log.0.lock().unwrap().len();
    for n in 0..20 {
        p.say(&format!(
            r#"{{"type":"log","level":"error","msg":"L-late {n}"}}"#
        ))
        .await;
    }
    settle().await;
    assert_eq!(
        log.0.lock().unwrap().len(),
        before,
        "nothing more is logged"
    );
}

#[tokio::test(start_paused = true)]
async fn the_log_budget_survives_restarts_and_a_stop_start() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(30), 64 * 1024, 16);
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut sent = 0;
    // a restart loop: every run prints 20 lines, then dies
    for _ in 0..4 {
        let mut p = h.next_ready_launch().await;
        for _ in 0..20 {
            p.stderr
                .write_all(format!("L-{sent}\n").as_bytes())
                .await
                .unwrap();
            sent += 1;
        }
        settle().await;
        p.die("exit status: 1");
        settle().await;
        tokio::time::advance(Duration::from_secs(2)).await;
    }
    let forwarded = output_lines(&log).len();
    assert!(forwarded <= 30, "{forwarded} lines against a budget of 30");
    assert!(forwarded >= 20, "{forwarded}");
    assert_eq!(log.containing("further output suppressed").len(), 1);

    // stopping and starting the plugin again does not refill it
    let mut fifth = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopping = tokio::spawn(async move {
        assert!(sup.stop("amp").await);
        sup
    });
    fifth.message_where(|m| *m == HostMessage::Shutdown).await;
    fifth.die("exit status: 0");
    h.sup = stopping.await.unwrap();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    tokio::time::advance(Duration::from_secs(10)).await;
    p.stderr.write_all(b"L-after the restart\n").await.unwrap();
    settle().await;
    assert_eq!(output_lines(&log).len(), forwarded);
    assert_eq!(log.containing("further output suppressed").len(), 1);
}

// --- lifecycle diagnostics go through the same budget ---------------------

#[tokio::test(start_paused = true)]
async fn spawn_errors_stop_being_logged_once_the_budget_is_used_up() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(6), 64 * 1024, 16);
    h.launcher.failures.store(100_000, Ordering::SeqCst);
    h.sup.start(plugin("amp"), ConfigValues::new());
    // an hour of 60 s backoffs: dozens of failed spawns
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert!(status_of(&h, "amp").restarts > 50);
    assert_eq!(log.containing("further output suppressed").len(), 1);
    let settled = log.0.lock().unwrap().len();
    tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
    assert_eq!(
        log.0.lock().unwrap().len(),
        settled,
        "the log stopped growing"
    );
}

#[tokio::test(start_paused = true)]
async fn crash_loops_stop_being_logged_once_the_budget_is_used_up() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(6), 64 * 1024, 16);
    h.sup.start(plugin("amp"), ConfigValues::new());
    for _ in 0..12 {
        h.next_ready_launch().await.die("exit status: 1");
    }
    settle().await;
    assert_eq!(log.containing("further output suppressed").len(), 1);
    let settled = log.0.lock().unwrap().len();
    for _ in 0..40 {
        h.next_ready_launch().await.die("exit status: 1");
    }
    settle().await;
    assert_eq!(log.0.lock().unwrap().len(), settled);
    assert!(status_of(&h, "amp").restarts >= 50, "the loop did run");
}

#[tokio::test(start_paused = true)]
async fn every_lifecycle_message_is_gated_after_the_budget() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(4), 64 * 1024, 16);
    // `starting` and `ready` are two lines of the budget, the stderr
    // lines the rest
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut first = h.next_ready_launch().await;
    for n in 0..30 {
        first
            .stderr
            .write_all(format!("noise {n}\n").as_bytes())
            .await
            .unwrap();
    }
    settle().await;
    assert_eq!(log.containing("further output suppressed").len(), 1);
    let settled = log.0.lock().unwrap().len();

    // a crash, then a protocol mismatch ("not restarting")
    first.die("exit status: 1");
    let mut second = h.next_launch().await;
    second.say(r#"{"type":"ready","protocol":2}"#).await;
    assert_eq!(second.signal().await, Signal::Kill);
    second.die("killed");
    settle().await;
    assert_eq!(status_of(&h, "amp").state, RunState::Failed);

    // a fresh start, a ready, then a stop that needs the whole
    // escalation and still leaves the process unreaped
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut third = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopping = tokio::spawn(async move {
        let clean = sup.stop("amp").await;
        (clean, sup)
    });
    assert_eq!(third.signal().await, Signal::Term);
    assert_eq!(third.signal().await, Signal::Kill);
    let (clean, sup) = stopping.await.unwrap();
    h.sup = sup;
    assert!(!clean);

    // and a start that is refused because the old process lives on
    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err());

    let all = log.0.lock().unwrap().clone();
    assert_eq!(
        all.len(),
        settled,
        "{:?}",
        all.iter().skip(settled).collect::<Vec<_>>()
    );
}

#[tokio::test(start_paused = true)]
async fn a_parser_error_is_cut_like_everything_else_a_plugin_influences() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let huge = "y".repeat(60_000);
    p.say(&format!(r#"{{"type":"log","level":"{huge}","msg":""}}"#))
        .await;
    p.say(&format!(r#"{{"type":"command","cmd":7,"x":"{huge}"}}"#))
        .await;
    p.say(&format!(r#"{{"type":"{huge}"}}"#)).await;
    settle().await;
    let ignored = log.containing("ignoring");
    assert!(ignored.len() >= 2, "{}", ignored.len());
    for (_, line) in ignored {
        assert!(line.len() < 512 + 64, "{} bytes", line.len());
    }
    assert_eq!(status_of(&h, "amp").invalid_lines, 2);
}

#[tokio::test(start_paused = true)]
async fn log_messages_keep_their_level() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    for level in ["info", "warn", "error"] {
        p.say(&format!(
            r#"{{"type":"log","level":"{level}","msg":"m-{level}"}}"#
        ))
        .await;
    }
    settle().await;
    let levels: Vec<_> = log
        .containing("m-")
        .into_iter()
        .map(|(level, _)| level)
        .collect();
    assert_eq!(
        levels,
        [
            tracing::Level::INFO,
            tracing::Level::WARN,
            tracing::Level::ERROR
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn stderr_lines_go_to_the_log_prefixed_with_the_plugin() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    p.stderr
        .write_all(b"booting\nsecond line\r\nlast, no newline")
        .await
        .unwrap();
    drop(p.stderr);
    settle().await;
    assert_eq!(
        log.starting("plugin amp:")
            .into_iter()
            .filter(|m| !m.contains("ready") && !m.contains("starting version"))
            .collect::<Vec<_>>(),
        [
            "plugin amp: booting",
            "plugin amp: second line",
            "plugin amp: last, no newline"
        ]
    );
}

// --- restart and backoff ---------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_plugin_that_keeps_dying_restarts_with_doubling_delays_capped_at_a_minute() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut launches = Vec::new();
    for _ in 0..9 {
        let p = h.next_launch().await;
        launches.push(p.launched);
        p.die("exit status: 1");
    }
    settle().await;
    let gaps: Vec<u64> = launches
        .windows(2)
        .map(|pair| match pair {
            [earlier, later] => (*later - *earlier).as_secs(),
            _ => unreachable!("windows of two"),
        })
        .collect();
    assert_eq!(gaps, [1, 2, 4, 8, 16, 32, 60, 60]);
    let status = status_of(&h, "amp");
    assert_eq!(status.restarts, 8);
    assert!(status.last_error.unwrap().contains("exit status: 1"));
}

#[tokio::test(start_paused = true)]
async fn five_minutes_of_uptime_reset_the_backoff() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await.die("crash"); // delay 1 s
    h.next_launch().await.die("crash"); // delay 2 s
    let third = h.next_ready_launch().await; // delay 4 s would follow
    tokio::time::sleep(Duration::from_secs(301)).await;
    third.die("crash");
    let died = Instant::now();
    let fourth = h.next_launch().await;
    assert_eq!(fourth.launched - died, Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn four_minutes_of_uptime_do_not_reset_the_backoff() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await.die("crash"); // delay 1 s
    let second = h.next_ready_launch().await;
    tokio::time::sleep(Duration::from_secs(240)).await;
    second.die("crash"); // delay 2 s
    let died = Instant::now();
    let third = h.next_launch().await;
    assert_eq!(third.launched - died, Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_cannot_be_started_backs_off_too() {
    let mut h = harness();
    h.launcher.failures.store(2, Ordering::SeqCst);
    let begun = Instant::now();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let p = h.next_launch().await;
    // the failed attempts at 0 s and 1 s, the successful one at 3 s
    assert_eq!(p.launched - begun, Duration::from_secs(3));
    assert!(status_of(&h, "amp")
        .last_error
        .unwrap()
        .contains("cannot start"));
}

#[tokio::test(start_paused = true)]
async fn no_ready_within_five_seconds_kills_the_plugin_and_counts_a_failure() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_launch().await;
    assert!(matches!(p.next_message().await, HostMessage::Hello { .. }));

    tokio::time::advance(Duration::from_millis(4900)).await;
    settle().await;
    assert!(p.signals.try_recv().is_err(), "not yet");
    assert_eq!(status_of(&h, "amp").state, RunState::Starting);

    // the idle clock jumps to the deadline: the kill comes at 5 s
    assert_eq!(p.signal().await, Signal::Kill);
    assert_eq!(p.launched.elapsed(), Duration::from_secs(5));
    let hung_since = p.launched;
    p.die("signal: 9 (SIGKILL)");

    let again = h.next_launch().await;
    assert_eq!(again.launched - hung_since, Duration::from_secs(5 + 1));
    let status = status_of(&h, "amp");
    assert_eq!(status.restarts, 1);
    assert!(status.last_error.unwrap().contains("no ready within 5s"));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_closing_stdout_before_ready_is_killed_and_restarted() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_launch().await;
    p.stdout.shutdown().await.unwrap();
    assert_eq!(p.signal().await, Signal::Kill);
    p.die("killed");
    h.next_launch().await;
    assert!(status_of(&h, "amp")
        .last_error
        .unwrap()
        .contains("closed stdout"));
}

#[tokio::test(start_paused = true)]
async fn a_protocol_mismatch_stops_the_plugin_for_good() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_launch().await;
    p.say(r#"{"type":"ready","protocol":2}"#).await;
    assert_eq!(p.signal().await, Signal::Kill);
    p.die("killed");
    settle().await;
    let status = status_of(&h, "amp");
    assert_eq!(status.state, RunState::Failed);
    assert!(status.last_error.unwrap().contains("protocol 2"));
    assert_eq!(log.containing("not restarting").len(), 1);

    tokio::time::advance(Duration::from_secs(600)).await;
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "never started again");

    // a fresh start (an updated plugin, a settings toggle) is allowed
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await;
}

// --- back-pressure ----------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_plugin_that_never_reads_stdin_keeps_the_queue_bounded() {
    // a 64-byte pipe: the writer blocks inside the first config
    let mut h = harness_with(Timings::default(), 64, 16);
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    settle().await;

    let mut most_queued = 0;
    for n in 0..1000 {
        h.sup.set_config(
            "amp",
            values(serde_json::json!({ "n": n, "pad": "x".repeat(200) })),
        );
        h.sup
            .set_state(frame(&format!("title {n} {}", "y".repeat(200))));
        tokio::task::yield_now().await;
        let queued = h
            .sup
            .plugins
            .get("amp")
            .expect("supervised")
            .ctx
            .shared
            .queued();
        most_queued = most_queued.max(queued);
    }
    assert!(most_queued <= 2, "{most_queued} messages queued");

    // the plugin wakes up: the latest config and the latest state
    // arrive, and no pile of stale ones
    let mut configs = Vec::new();
    let mut states = Vec::new();
    for message in p.drain(Duration::from_secs(5)).await {
        match message {
            HostMessage::Config { values } => configs.push(values),
            HostMessage::State(frame) => states.push(frame),
            HostMessage::Hello { .. } => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        configs.last().and_then(|c| c.get("n")),
        Some(&serde_json::json!(999)),
        "the config is never dropped"
    );
    assert!(configs.len() <= 3, "{} configs", configs.len());
    assert!(
        states
            .last()
            .is_some_and(|s| s.title.starts_with("title 999 ")),
        "the newest state wins"
    );
    assert!(states.len() <= 3, "{} states", states.len());
}

#[tokio::test(start_paused = true)]
async fn a_blocked_stdin_does_not_stop_the_plugins_commands_arriving() {
    let mut h = harness_with(Timings::default(), 64, 16);
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    h.sup
        .set_config("amp", values(serde_json::json!({ "pad": "x".repeat(500) })));
    settle().await;
    p.command("play-pause").await;
    settle().await;
    assert_eq!(h.received_commands(), [Command::PlayPause]);
}

// --- shutdown ---------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_plugin_that_exits_on_shutdown_is_not_signalled() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let begun = Instant::now();
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move {
        sup.stop("amp").await;
        sup
    });
    p.message_where(|m| *m == HostMessage::Shutdown).await;
    p.die("exit status: 0");
    let sup = stopped.await.unwrap();
    assert!(begun.elapsed() < Duration::from_millis(500));
    assert!(sup.status("amp").is_none());
}

#[tokio::test(start_paused = true)]
async fn a_child_ignoring_sigterm_is_killed_after_two_more_seconds() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move { sup.shutdown().await });

    p.message_where(|m| *m == HostMessage::Shutdown).await;
    let asked = Instant::now();
    // shutdown is ignored: SIGTERM follows after the 2 s grace…
    assert_eq!(p.signal().await, Signal::Term);
    assert_eq!(asked.elapsed(), Duration::from_secs(2));
    // …which is ignored too: SIGKILL after 2 s more
    assert_eq!(p.signal().await, Signal::Kill);
    assert_eq!(asked.elapsed(), Duration::from_secs(4));
    p.die("signal: 9 (SIGKILL)");
    stopped.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_never_dies_cannot_hold_the_shutdown_forever_and_is_reported() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let _p = h.next_ready_launch().await;
    let begun = Instant::now();
    let survivors = h.sup.shutdown().await;
    // 2 s + 2 s + 2 s of grace, then it is given up on—and named
    assert_eq!(begun.elapsed(), Duration::from_secs(6));
    assert_eq!(survivors, ["amp"]);
}

#[tokio::test(start_paused = true)]
async fn shutdown_names_only_the_plugins_that_did_not_exit() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.sup.start(plugin("knob"), ConfigValues::new());
    let mut amp = h.next_ready_launch().await;
    let mut knob = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move { sup.shutdown().await });
    knob.message_where(|m| *m == HostMessage::Shutdown).await;
    knob.die("exit status: 0");
    // amp never exits, whatever it is sent
    assert_eq!(amp.signal().await, Signal::Term);
    assert_eq!(amp.signal().await, Signal::Kill);
    assert_eq!(stopped.await.unwrap(), ["amp"]);
}

#[tokio::test(start_paused = true)]
async fn stop_says_whether_the_process_is_confirmed_gone() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move {
        let clean = sup.stop("amp").await;
        (clean, sup)
    });
    p.message_where(|m| *m == HostMessage::Shutdown).await;
    p.die("exit status: 0");
    let (clean, mut sup) = stopped.await.unwrap();
    assert!(clean);
    assert!(sup.stop("never-started").await, "nothing to wait for");
}

// --- an unconfirmed kill ------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_child_that_survives_sigkill_is_never_replaced() {
    let (log, _guard) = capture_log();
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    // no `ready`: the hello timeout kills it, but its exit never comes
    let mut p = h.next_launch().await;
    assert_eq!(p.signal().await, Signal::Kill);
    tokio::time::sleep(Duration::from_secs(3)).await;

    let status = status_of(&h, "amp");
    assert_eq!(status.state, RunState::Failed);
    assert!(
        status.last_error.unwrap().contains("did not exit"),
        "the reason says so"
    );
    assert_eq!(log.containing("not restarting").len(), 1);

    // no backoff restart, however long we wait…
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert!(h.plugins.try_recv().is_err(), "no replacement");
    // …and an explicit start is refused while the old one may still run
    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "start refused");
    assert_eq!(log.containing("has not exited").len(), 1);

    // the reaper finally reports the exit: now a start goes through
    p.die("signal: 9 (SIGKILL)");
    settle().await;
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await;
}

#[tokio::test(start_paused = true)]
async fn a_stopped_but_unreaped_plugin_blocks_a_new_start_of_that_name() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopping = tokio::spawn(async move {
        let clean = sup.stop("amp").await;
        (clean, sup)
    });
    assert_eq!(p.signal().await, Signal::Term);
    assert_eq!(p.signal().await, Signal::Kill);
    let (clean, sup) = stopping.await.unwrap();
    h.sup = sup;
    assert!(!clean, "reported, not claimed as stopped");

    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "no second process");
    p.die("killed");
    settle().await;
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await;
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_hangs_on_a_full_stdin_is_still_stopped() {
    let mut h = harness_with(Timings::default(), 64, 16);
    h.sup.start(
        plugin("amp"),
        values(serde_json::json!({ "pad": "x".repeat(500) })),
    );
    let mut p = h.next_ready_launch().await;
    settle().await;
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move { sup.shutdown().await });
    // the writer is stuck inside the config, so `shutdown` cannot be
    // written: the signals still come
    assert_eq!(p.signal().await, Signal::Term);
    assert_eq!(p.signal().await, Signal::Kill);
    p.die("killed");
    stopped.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_every_plugin_at_once() {
    let mut h = harness();
    for name in ["amp", "knob", "lamp"] {
        h.sup.start(plugin(name), ConfigValues::new());
    }
    let mut running = Vec::new();
    for _ in 0..3 {
        running.push(h.next_ready_launch().await);
    }
    let begun = Instant::now();
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move {
        sup.shutdown().await;
        sup
    });
    for p in &mut running {
        p.message_where(|m| *m == HostMessage::Shutdown).await;
    }
    for p in running {
        p.die("exit status: 0");
    }
    let sup = stopped.await.unwrap();
    assert!(begun.elapsed() < Duration::from_millis(500), "in parallel");
    for name in ["amp", "knob", "lamp"] {
        assert!(sup.status(name).is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn stopping_one_plugin_leaves_the_others_running() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.sup.start(plugin("knob"), ConfigValues::new());
    let mut amp = h.next_ready_launch().await;
    let mut knob = h.next_ready_launch().await;
    let mut sup = h.sup;
    let stopped = tokio::spawn(async move {
        sup.stop("amp").await;
        sup
    });
    amp.message_where(|m| *m == HostMessage::Shutdown).await;
    amp.die("exit status: 0");
    let sup = stopped.await.unwrap();
    assert_eq!(sup.status("knob").unwrap().state, RunState::Running);
    knob.command("next-track").await;
    settle().await;
    assert!(knob
        .drain(Duration::from_secs(1))
        .await
        .iter()
        .all(|m| *m != HostMessage::Shutdown));
}

#[tokio::test(start_paused = true)]
async fn a_stop_during_the_backoff_cancels_the_restart() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await.die("crash");
    settle().await;
    assert_eq!(status_of(&h, "amp").state, RunState::Backoff);
    h.sup.stop("amp").await;
    tokio::time::advance(Duration::from_secs(120)).await;
    settle().await;
    assert!(h.plugins.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn dropping_the_supervisor_drops_every_process_handle() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    let mut p = h.next_ready_launch().await;
    drop(h.sup);
    // the signal sender went with the task: the real launcher's
    // reaper kills the child on that, the fake sees the channel close
    assert!(p.signals.recv().await.is_none());
}

// --- the line reader --------------------------------------------------

mod line_reader {
    use super::super::lines::{Line, LineReader, MAX_LINE};
    use tokio::io::{duplex, AsyncWriteExt as _, BufReader};

    async fn read_all(input: Vec<u8>) -> Vec<Line> {
        let (mut tx, rx) = duplex(1024);
        let writer = tokio::spawn(async move {
            tx.write_all(&input).await.unwrap();
        });
        let mut reader = LineReader::new(BufReader::with_capacity(16, rx));
        let mut lines = Vec::new();
        while let Some(line) = reader.next().await.unwrap() {
            lines.push(line);
        }
        writer.await.unwrap();
        lines
    }

    fn text(line: &str) -> Line {
        Line::Text(line.to_string())
    }

    #[tokio::test]
    async fn lines_split_at_newlines_across_small_reads() {
        assert_eq!(
            read_all(b"first line here\nsecond\n\nfourth\n".to_vec()).await,
            [
                text("first line here"),
                text("second"),
                text(""),
                text("fourth")
            ]
        );
    }

    #[tokio::test]
    async fn a_final_line_without_a_newline_counts_and_crlf_is_trimmed() {
        assert_eq!(
            read_all(b"one\r\ntwo".to_vec()).await,
            [text("one"), text("two")]
        );
    }

    #[tokio::test]
    async fn an_empty_stream_has_no_lines() {
        assert_eq!(read_all(Vec::new()).await, []);
    }

    #[tokio::test]
    async fn invalid_utf8_is_replaced_not_fatal() {
        assert_eq!(read_all(b"a\xffb\n".to_vec()).await, [text("a\u{fffd}b")]);
    }

    #[tokio::test]
    async fn an_overlong_line_is_reported_and_the_next_one_still_reads() {
        let mut input = vec![b'x'; MAX_LINE + 1];
        input.extend_from_slice(b"\nok\n");
        assert_eq!(read_all(input).await, [Line::TooLong, text("ok")]);
    }

    #[tokio::test]
    async fn a_line_of_exactly_the_limit_is_kept() {
        let mut input = vec![b'x'; MAX_LINE];
        input.push(b'\n');
        let lines = read_all(input).await;
        assert_eq!(lines.len(), 1);
        assert!(matches!(lines.first(), Some(Line::Text(t)) if t.len() == MAX_LINE));
    }

    #[tokio::test]
    async fn an_overlong_unterminated_tail_is_reported() {
        assert_eq!(read_all(vec![b'x'; 3 * MAX_LINE]).await, [Line::TooLong]);
    }
}

// --- the outbox -------------------------------------------------------

mod outbox {
    use super::super::outbox::Outbox;
    use super::{frame, values};
    use mestro_ipc::plugin::HostMessage;

    fn ready() -> Outbox {
        let mut outbox = Outbox::default();
        outbox.set_ready();
        outbox
    }

    #[test]
    fn nothing_but_shutdown_goes_out_before_ready() {
        let mut outbox = Outbox::default();
        outbox.set_config(values(serde_json::json!({ "a": 1 })));
        outbox.set_state(frame("x"));
        assert_eq!(outbox.next(true), None);
        outbox.request_shutdown();
        assert_eq!(outbox.next(true), Some(HostMessage::Shutdown));
        assert_eq!(outbox.next(true), None, "once");
    }

    #[test]
    fn config_goes_before_state_and_a_newer_one_replaces_an_unsent_older() {
        let mut outbox = ready();
        outbox.set_state(frame("old"));
        outbox.set_state(frame("new"));
        outbox.set_config(values(serde_json::json!({ "a": 1 })));
        outbox.set_config(values(serde_json::json!({ "a": 2 })));
        assert_eq!(outbox.len(), 2);
        assert_eq!(
            outbox.next(true),
            Some(HostMessage::Config {
                values: values(serde_json::json!({ "a": 2 }))
            })
        );
        assert_eq!(outbox.next(true), Some(HostMessage::State(frame("new"))));
        assert_eq!(outbox.next(true), None);
        assert_eq!(outbox.len(), 0);
    }

    #[test]
    fn a_state_waits_while_not_allowed_but_a_config_does_not() {
        let mut outbox = ready();
        outbox.set_state(frame("x"));
        assert_eq!(outbox.next(false), None);
        assert_eq!(outbox.len(), 1, "still queued");
        outbox.set_config(values(serde_json::json!({})));
        assert!(matches!(
            outbox.next(false),
            Some(HostMessage::Config { .. })
        ));
        assert_eq!(outbox.next(true), Some(HostMessage::State(frame("x"))));
    }

    #[test]
    fn rearming_resends_the_latest_of_both() {
        let mut outbox = ready();
        outbox.set_config(values(serde_json::json!({ "a": 1 })));
        outbox.set_state(frame("x"));
        while outbox.next(true).is_some() {}
        outbox.rearm();
        assert_eq!(outbox.next(true), None, "not before the next ready");
        outbox.set_ready();
        assert!(matches!(
            outbox.next(true),
            Some(HostMessage::Config { .. })
        ));
        assert!(matches!(outbox.next(true), Some(HostMessage::State(_))));
        assert_eq!(outbox.next(true), None);
    }
}

// --- backoff ----------------------------------------------------------

#[test]
fn backoff_doubles_caps_and_resets_after_a_stable_run() {
    let mut backoff = Backoff::new(&Timings::default());
    let secs = |backoff: &mut Backoff, uptime: u64| {
        backoff.after_failure(Duration::from_secs(uptime)).as_secs()
    };
    let series: Vec<u64> = (0..9).map(|_| secs(&mut backoff, 1)).collect();
    assert_eq!(series, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    assert_eq!(secs(&mut backoff, 299), 60, "just short of stable");
    assert_eq!(secs(&mut backoff, 300), 1, "stable: the series restarts");
    assert_eq!(secs(&mut backoff, 1), 2);
    // a huge failure count cannot overflow
    backoff.failures = u32::MAX;
    assert_eq!(secs(&mut backoff, 1), 60);
}

// --- the real launcher: the leader stays unreaped until the last group signal

mod real_launcher {
    use super::super::process::{GroupSignal, Process, ProcessLauncher};
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    /// the state letter of `/proc/<pid>/stat` (`Z` = zombie), None once reaped
    fn proc_state(pid: i32) -> Option<char> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.trim_start().chars().next()
    }

    /// launch, retrying ETXTBSY: a test thread that forks while
    /// another one still holds its freshly written script open for
    /// writing leaks that fd into the child, and exec of the script
    /// fails with "Text file busy" until the fork execs or exits
    fn launch(launcher: &ProcessLauncher, plugin: &Plugin) -> Process {
        for _ in 0..50 {
            match launcher.launch(plugin) {
                Err(e) if e.raw_os_error() == Some(26) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                other => return other.unwrap(),
            }
        }
        panic!("the script stayed busy");
    }

    fn script_plugin(dir: &std::path::Path, body: &str) -> Plugin {
        let plugin_dir = dir.join("amp");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            "name = \"amp\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n",
        )
        .unwrap();
        let run = plugin_dir.join("run");
        std::fs::write(&run, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
        Plugin::load(&plugin_dir).unwrap()
    }

    type Seen = Arc<Mutex<Vec<(i32, i32, Option<char>)>>>;

    fn recording_launcher() -> (ProcessLauncher, Seen) {
        let seen: Seen = Arc::default();
        let record = seen.clone();
        let signal: GroupSignal = Arc::new(move |pgid, signal| {
            record
                .lock()
                .unwrap()
                .push((pgid, signal, proc_state(pgid)));
            let _ = mestro_os::signal(-pgid, signal);
        });
        (ProcessLauncher::with_signal(signal), seen)
    }

    #[tokio::test]
    async fn the_group_is_killed_while_the_leader_is_still_a_zombie() {
        let dir = tempfile::tempdir().unwrap();
        // a leader that exits at once and leaves a sleeper behind
        let plugin = script_plugin(dir.path(), "sleep 300 &\nexit 0");
        let (launcher, seen) = recording_launcher();
        let mut process = launch(&launcher, &plugin);
        let how = tokio::time::timeout(Duration::from_secs(10), &mut process.exit)
            .await
            .expect("the leader exits")
            .expect("an exit notice");
        assert!(how.contains("exit status: 0"), "{how}");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "one group kill after the leader's exit");
        let Some(&(pgid, signal, state)) = seen.first() else {
            panic!("no group signal");
        };
        assert_eq!(signal, 9);
        assert_eq!(
            state,
            Some('Z'),
            "the leader (pid {pgid}) was still unreaped, so its number could not be reused"
        );
        // and once the exit is reported it has been reaped
        assert_eq!(proc_state(pgid), None);
    }

    #[tokio::test]
    async fn a_signal_sent_while_the_leader_lives_finds_it_running() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = script_plugin(dir.path(), "exec sleep 300");
        let (launcher, seen) = recording_launcher();
        let mut process = launch(&launcher, &plugin);
        process.signals.send(Signal::Kill).unwrap();
        tokio::time::timeout(Duration::from_secs(10), &mut process.exit)
            .await
            .expect("killed")
            .expect("an exit notice");
        let seen = seen.lock().unwrap();
        // the requested SIGKILL first (leader alive), then the cleanup
        // after its exit (leader a zombie)
        let states: Vec<_> = seen.iter().map(|(_, _, state)| *state).collect();
        assert!(
            states.first().copied().flatten().is_some_and(|s| s != 'Z'),
            "{states:?}"
        );
        assert_eq!(states.last().copied().flatten(), Some('Z'), "{states:?}");
    }

    #[tokio::test]
    async fn nothing_is_signalled_after_the_leader_was_reaped() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = script_plugin(dir.path(), "exit 3");
        let (launcher, seen) = recording_launcher();
        let mut process = launch(&launcher, &plugin);
        tokio::time::timeout(Duration::from_secs(10), &mut process.exit)
            .await
            .unwrap()
            .unwrap();
        // a late request (the supervisor's escalation racing the exit)
        // and the dropped channel must not signal a number that is free
        let before = seen.lock().unwrap().len();
        let _ = process.signals.send(Signal::Kill);
        drop(process.signals);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(seen.lock().unwrap().len(), before);
    }

    /// the exit check never reports the leader's exit: like a process
    /// stuck in uninterruptible I/O, it survives everything mestro
    /// can send — dropping the runtime must not wait for it. The
    /// reaper is driven until it has polled the exit at least twice
    /// (once at once, once from the 50 ms interval), so the drop is
    /// proven against an actively waiting task, not an unpolled one
    #[test]
    fn an_actively_waiting_reaper_cannot_stall_the_runtime_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = script_plugin(dir.path(), "exit 0");
        let polls = Arc::new(AtomicUsize::new(0));
        let seen = polls.clone();
        let exit_check = move |_pid: i32| {
            polls.fetch_add(1, Ordering::SeqCst);
            None
        };
        let launcher = ProcessLauncher::with_exit_check(Arc::new(exit_check));
        let (done, late) = std::sync::mpsc::channel::<()>();
        let joining = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async {
                let process = launch(&launcher, &plugin);
                let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
                while seen.load(Ordering::SeqCst) < 2 {
                    assert!(
                        tokio::time::Instant::now() < deadline,
                        "the reaper never polled the leader's exit"
                    );
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                drop(process);
            });
            drop(rt);
            let _ = done.send(());
        });
        late.recv_timeout(Duration::from_secs(2))
            .expect("the runtime shut down within the bound");
        joining.join().unwrap();
    }

    /// the real launcher, a real live leader (`exec sleep 300`), and
    /// no seam: the reaper's own waitid must not block — it polls the
    /// running leader (twice, under a short real sleep), then the
    /// runtime drops under an independent watchdog. Without NOHANG
    /// the first poll would block the runtime thread and the
    /// watchdog fires.
    #[test]
    fn a_live_leader_under_the_real_launcher_does_not_stall_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = script_plugin(dir.path(), "exec sleep 300");
        let launcher = ProcessLauncher::new();
        let (done, late) = std::sync::mpsc::channel::<()>();
        let joining = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let process = rt.block_on(async {
                let process = launch(&launcher, &plugin);
                tokio::time::sleep(Duration::from_millis(120)).await;
                process
            });
            drop(rt);
            drop(process);
            let _ = done.send(());
        });
        late.recv_timeout(Duration::from_secs(3))
            .expect("the runtime shut down within the watchdog");
        joining.join().unwrap();
    }
}

// --- a cancelled stop or shutdown keeps the start lock ---------------

#[tokio::test(start_paused = true)]
async fn a_cancelled_stop_does_not_lose_the_start_lock() {
    let mut h = harness();
    h.sup.start(plugin("amp"), ConfigValues::new());
    // never ready, never exiting: whatever mestro sends, it stays
    let first = h.next_launch().await;

    // the stop is cancelled mid-escalation
    let stopped = tokio::time::timeout(Duration::from_millis(100), h.sup.stop("amp")).await;
    assert!(stopped.is_err(), "the stop did not finish");

    // while the old process is unconfirmed, no replacement starts
    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "no second process");

    // the abandoned stop runs its course on its own: SIGTERM, SIGKILL,
    // still no exit — Failed, never Backoff. The escalation is a chain
    // of timers, so the clock advances until it is through.
    let mut state = status_of(&h, "amp").state;
    for _ in 0..30 {
        if state == RunState::Failed {
            break;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
        state = status_of(&h, "amp").state;
    }
    let status = status_of(&h, "amp");
    assert_eq!(status.state, RunState::Failed);
    assert!(status.last_error.unwrap().contains("did not exit"));
    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "still refused");

    // the reaper finally reports: now a start goes through
    first.die("signal: 9 (SIGKILL)");
    settle().await;
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await;
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_shutdown_does_not_lose_the_start_locks() {
    let mut h = harness();
    for name in ["amp", "knob"] {
        h.sup.start(plugin(name), ConfigValues::new());
    }
    let first = h.next_launch().await;
    let second = h.next_launch().await;

    let stopped = tokio::time::timeout(Duration::from_millis(100), h.sup.shutdown()).await;
    assert!(stopped.is_err(), "the shutdown did not finish");

    // no replacement while the old processes are unconfirmed
    for name in ["amp", "knob"] {
        h.sup.start(plugin(name), ConfigValues::new());
    }
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "no replacements");

    // the abandoned stops finish; the exits confirm; starts go through
    tokio::time::advance(Duration::from_secs(10)).await;
    first.die("killed");
    second.die("killed");
    settle().await;
    for name in ["amp", "knob"] {
        h.sup.start(plugin(name), ConfigValues::new());
        h.next_launch().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_cancelled_between_two_waits_keeps_the_first_lock() {
    let mut h = harness();
    for name in ["amp", "knob"] {
        h.sup.start(plugin(name), ConfigValues::new());
    }
    let amp = h.next_launch().await;
    let mut knob = h.next_launch().await;
    knob.ready().await;
    settle().await;

    // amp's run ends with its process unconfirmed (it survives the
    // escalation); knob is alive and answers a shutdown only later
    h.sup.stop_signal_only("amp");
    for _ in 0..30 {
        if status_of(&h, "amp").state == RunState::Failed {
            break;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
    }
    assert_eq!(status_of(&h, "amp").state, RunState::Failed);

    // the shutdown gets through amp (already finished) and is
    // cancelled while it waits on knob
    let stopped = tokio::time::timeout(Duration::from_millis(100), h.sup.shutdown()).await;
    assert!(stopped.is_err(), "the shutdown did not finish");

    // amp's process is still unconfirmed: no replacement
    h.sup.start(plugin("amp"), ConfigValues::new());
    settle().await;
    assert!(h.plugins.try_recv().is_err(), "no replacement for amp");

    // a second shutdown neither panics nor loses anything
    tokio::time::advance(Duration::from_secs(10)).await;
    knob.die("killed");
    settle().await;
    let held = h.sup.shutdown().await;
    assert_eq!(held, vec!["amp".to_string()], "amp is still held");

    amp.die("signal: 9 (SIGKILL)");
    settle().await;
    h.sup.start(plugin("amp"), ConfigValues::new());
    h.next_launch().await;
}

// --- the per-name gates are bounded too ---------------------------------

#[tokio::test(start_paused = true)]
async fn beyond_a_lifetime_of_names_new_ones_share_one_bounded_gate() {
    let (log, _guard) = capture_log();
    let mut h = harness_with(timings_with_budget(4), 64 * 1024, 16);
    // every name gets its own gate, up to the lifetime cap
    for n in 0..256 {
        h.sup
            .start(plugin(&format!("p{n:03}")), ConfigValues::new());
    }
    assert_eq!(log.containing("share one log budget").len(), 0);

    // the 257th name shares the overflow gate and uses up its budget;
    // the earlier launches are kept alive so only over1(s output
    // counts against the shared budget
    h.sup.start(plugin("over1"), ConfigValues::new());
    let mut earlier = Vec::new();
    for _ in 0..256 {
        earlier.push(h.next_launch().await);
    }
    let mut first = h.next_launch().await;
    first.ready().await;
    for n in 0..10 {
        first
            .stderr
            .write_all(format!("L-over1 {n}\n").as_bytes())
            .await
            .unwrap();
    }
    settle().await;
    assert_eq!(log.containing("share one log budget").len(), 1);
    assert_eq!(log.containing("plugin over1: starting version").len(), 1);
    assert_eq!(log.containing("further output suppressed").len(), 1);

    // the 258th name gets nothing: the shared budget is used up
    h.sup.start(plugin("over2"), ConfigValues::new());
    settle().await;
    assert_eq!(log.containing("plugin over2").len(), 0);
    assert_eq!(log.containing("share one log budget").len(), 1, "once");
}
