// a plugin's output is untrusted: no panicking indexing
#![deny(clippy::indexing_slicing)]

//! Runs plugins as supervised child processes. One task per plugin
//! owns its life: spawn, `hello`/`ready` handshake, stdout and
//! stderr readers, a stdin writer, restart with backoff, shutdown.
//! Nothing a plugin does reaches past its own task: garbage on
//! stdout is logged and counted, a flood of lines is throttled, a
//! plugin that stops reading stdin only ever holds a constant-size
//! outbox ([`outbox`]), a crash or a hang ends in a restart, and
//! the player keeps working with every plugin dead.
//!
//! Timings (all in [`Timings`]): no `ready` within 5 s kills the
//! plugin and counts a failure; failures restart after 1 s, 2 s,
//! 4 s … capped at 60 s, the series resetting after 5 min of
//! uptime; a stop sends `shutdown`, then SIGTERM after 2 s, then
//! SIGKILL after 2 more; `state` frames go out at most every
//! 100 ms.
//!
//! The commands a plugin sends leave as [`PluginCommand`]s on the
//! channel the host was built with: only control commands pass
//! (`Command::is_control`), like the ctl socket.

mod lines;
mod outbox;
mod process;
#[cfg(test)]
mod tests;
mod throttle;

use crate::manifest::Plugin;
use lines::{Line, LineReader};
use mestro_ipc::command::Command;
use mestro_ipc::plugin::{
    encode_line, ConfigValues, HostMessage, LineError, LogLevel, PluginMessage, StateFrame,
    PROTOCOL,
};
use outbox::{Outbox, Shared};
use process::{Launch, Process, ProcessLauncher, Signal};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use throttle::Throttle;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// every duration the supervisor acts on; the defaults are the
/// protocol's, tests shorten them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    /// how long a fresh plugin has to answer `hello`
    pub hello_timeout: Duration,
    /// after `shutdown`, before SIGTERM
    pub shutdown_grace: Duration,
    /// after SIGTERM, before SIGKILL
    pub term_grace: Duration,
    /// after SIGKILL, before giving up on the exit
    pub kill_wait: Duration,
    /// the first restart delay; it doubles per failure
    pub backoff_base: Duration,
    pub backoff_cap: Duration,
    /// a run this long resets the backoff series
    pub stable_uptime: Duration,
    /// the least time between two `state` frames
    pub state_gap: Duration,
    /// how long the readers may still drain after the process is gone
    pub drain: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(5),
            shutdown_grace: Duration::from_secs(2),
            term_grace: Duration::from_secs(2),
            kill_wait: Duration::from_secs(2),
            backoff_base: Duration::from_secs(1),
            backoff_cap: Duration::from_secs(60),
            stable_uptime: Duration::from_secs(300),
            state_gap: Duration::from_millis(100),
            drain: Duration::from_millis(200),
        }
    }
}

/// a control command a plugin sent, with the plugin's name
#[derive(Debug, Clone, PartialEq)]
pub struct PluginCommand {
    pub plugin: String,
    pub command: Command,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RunState {
    /// launched, `hello` sent, no `ready` yet
    #[default]
    Starting,
    Running,
    /// failed; waiting to be restarted
    Backoff,
    /// given up for good (the plugin speaks another protocol)
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginStatus {
    pub state: RunState,
    /// how often the plugin was started again after a failure
    pub restarts: u32,
    pub last_error: Option<String>,
    /// stdout lines that were not valid messages
    pub invalid_lines: u32,
    /// commands refused (not control commands, or unknown)
    pub rejected_commands: u32,
}

/// the supervisor of all plugins
pub struct Supervisor {
    mestro_version: String,
    commands: mpsc::Sender<PluginCommand>,
    launcher: Arc<dyn Launch>,
    timings: Timings,
    last_state: Option<StateFrame>,
    plugins: BTreeMap<String, Running>,
}

/// what the supervisor holds of one plugin
struct Running {
    ctx: Arc<Ctx>,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Drop for Running {
    // the hard stop: aborting drops the process handle, which kills it
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Supervisor {
    /// `mestro_version` goes into `hello`; plugin commands go to
    /// `commands` (a full channel drops the command, never blocks
    /// the plugin's reader)
    pub fn new(mestro_version: impl Into<String>, commands: mpsc::Sender<PluginCommand>) -> Self {
        Self {
            mestro_version: mestro_version.into(),
            commands,
            launcher: Arc::new(ProcessLauncher),
            timings: Timings::default(),
            last_state: None,
            plugins: BTreeMap::new(),
        }
    }

    pub fn with_timings(mut self, timings: Timings) -> Self {
        self.timings = timings;
        self
    }

    #[cfg(test)]
    fn with_launcher(mut self, launcher: Arc<dyn Launch>) -> Self {
        self.launcher = launcher;
        self
    }

    /// start `plugin` with its config values; a plugin already
    /// running just gets the new values. Needs a tokio runtime.
    pub fn start(&mut self, plugin: Plugin, config: ConfigValues) {
        let name = plugin.manifest.name.clone();
        if let Some(running) = self.plugins.get(&name) {
            if !running.task.is_finished() {
                running
                    .ctx
                    .shared
                    .update(|outbox| outbox.set_config(config));
                return;
            }
        }
        tracing::info!(
            "plugin {name}: starting version {}",
            plugin.manifest.version
        );
        let ctx = Arc::new(Ctx {
            plugin,
            mestro_version: self.mestro_version.clone(),
            launcher: self.launcher.clone(),
            timings: self.timings,
            commands: self.commands.clone(),
            shared: Shared::default(),
            status: Mutex::new(PluginStatus::default()),
            unknown_types: Mutex::new(BTreeSet::new()),
        });
        ctx.shared.update(|outbox| {
            outbox.set_config(config);
            if let Some(frame) = self.last_state.clone() {
                outbox.set_state(frame);
            }
        });
        let (stop, stop_rx) = watch::channel(false);
        let task = tokio::spawn(supervise(ctx.clone(), stop_rx));
        self.plugins.insert(name, Running { ctx, stop, task });
    }

    /// new config values for a running plugin; an unsent older set
    /// is superseded (the values are the whole config, nothing is lost)
    pub fn set_config(&self, name: &str, values: ConfigValues) {
        if let Some(running) = self.plugins.get(name) {
            running
                .ctx
                .shared
                .update(|outbox| outbox.set_config(values));
        }
    }

    /// the player's state for every plugin, now and for plugins
    /// started later
    pub fn set_state(&mut self, frame: StateFrame) {
        for running in self.plugins.values() {
            running
                .ctx
                .shared
                .update(|outbox| outbox.set_state(frame.clone()));
        }
        self.last_state = Some(frame);
    }

    /// stop one plugin gracefully; returns once it is gone
    pub async fn stop(&mut self, name: &str) {
        let Some(mut running) = self.plugins.remove(name) else {
            return;
        };
        running.stop.send_replace(true);
        let _ = (&mut running.task).await;
    }

    /// stop every plugin, all at once; returns once all are gone
    pub async fn shutdown(&mut self) {
        let mut all = std::mem::take(&mut self.plugins);
        for running in all.values() {
            running.stop.send_replace(true);
        }
        for running in all.values_mut() {
            let _ = (&mut running.task).await;
        }
    }

    pub fn status(&self, name: &str) -> Option<PluginStatus> {
        self.plugins
            .get(name)
            .map(|running| running.ctx.status().clone())
    }
}

/// everything one plugin's tasks share
struct Ctx {
    plugin: Plugin,
    mestro_version: String,
    launcher: Arc<dyn Launch>,
    timings: Timings,
    commands: mpsc::Sender<PluginCommand>,
    shared: Shared,
    status: Mutex<PluginStatus>,
    /// the message types already reported as unknown
    unknown_types: Mutex<BTreeSet<String>>,
}

/// at most this many distinct unknown types are remembered
const MAX_REMEMBERED_TYPES: usize = 16;
/// log lines are clipped to this many characters
const MAX_LOGGED_CHARS: usize = 300;

impl Ctx {
    fn name(&self) -> &str {
        &self.plugin.manifest.name
    }

    fn status(&self) -> MutexGuard<'_, PluginStatus> {
        // plain assignments only: a poisoned status is still consistent
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_run_state(&self, state: RunState) {
        self.status().state = state;
    }

    fn record_failure(&self, reason: &str) {
        self.status().last_error = Some(reason.to_string());
    }

    /// the first time a type is unknown it is logged; later never
    fn note_unknown_type(&self, kind: &str) {
        let first = {
            let mut seen = self
                .unknown_types
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            seen.len() < MAX_REMEMBERED_TYPES && seen.insert(kind.to_string())
        };
        if first {
            tracing::warn!(
                "plugin {}: ignoring messages of unknown type {:?}",
                self.name(),
                clip(kind)
            );
        }
    }

    /// a plugin's command line: control commands go on, the rest
    /// is refused
    fn accept_command(&self, wire: &str, throttle: &mut Throttle) {
        let name = self.name();
        let refuse = |why: &str, throttle: &mut Throttle| {
            self.status().rejected_commands += 1;
            if throttle.admit() {
                tracing::warn!("plugin {name}: rejected command {:?}: {why}", clip(wire));
            }
        };
        match Command::parse(wire) {
            None => refuse("unknown command", throttle),
            Some(command) if !command.is_control() => refuse("not a control command", throttle),
            Some(command) => {
                let sent = self.commands.try_send(PluginCommand {
                    plugin: name.to_string(),
                    command,
                });
                if sent.is_err() && throttle.admit() {
                    tracing::warn!(
                        "plugin {name}: command {:?} dropped, queue full",
                        clip(wire)
                    );
                }
            }
        }
    }
}

fn clip(text: &str) -> String {
    let mut clipped: String = text.chars().take(MAX_LOGGED_CHARS).collect();
    if clipped.len() < text.len() {
        clipped.push('…');
    }
    clipped
}

/// aborts its task when dropped
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 1 s, 2 s, 4 s … up to the cap; a long enough run starts the
/// series over
struct Backoff {
    base: Duration,
    cap: Duration,
    stable: Duration,
    failures: u32,
}

impl Backoff {
    fn new(timings: &Timings) -> Self {
        Self {
            base: timings.backoff_base,
            cap: timings.backoff_cap,
            stable: timings.stable_uptime,
            failures: 0,
        }
    }

    /// the delay after a failure of a run that lasted `uptime`
    fn after_failure(&mut self, uptime: Duration) -> Duration {
        if uptime >= self.stable {
            self.failures = 0;
        }
        let factor = 1u32 << self.failures.min(20);
        self.failures = self.failures.saturating_add(1);
        self.base
            .checked_mul(factor)
            .unwrap_or(self.cap)
            .min(self.cap)
    }
}

enum RunEnd {
    /// we stopped it
    Stopped,
    /// it died, hung or misbehaved: restart after a delay
    Failed(String),
    /// restarting cannot help
    Fatal(String),
}

async fn supervise(ctx: Arc<Ctx>, mut stop: watch::Receiver<bool>) {
    let mut backoff = Backoff::new(&ctx.timings);
    let mut started_before = false;
    loop {
        if started_before {
            ctx.status().restarts += 1;
        }
        started_before = true;
        let started = Instant::now();
        match run_once(&ctx, &mut stop).await {
            RunEnd::Stopped => {
                ctx.set_run_state(RunState::Stopped);
                tracing::info!("plugin {}: stopped", ctx.name());
                return;
            }
            RunEnd::Fatal(reason) => {
                tracing::error!("plugin {}: {reason}; not restarting", ctx.name());
                ctx.record_failure(&reason);
                ctx.set_run_state(RunState::Failed);
                return;
            }
            RunEnd::Failed(reason) => {
                let delay = backoff.after_failure(started.elapsed());
                tracing::warn!("plugin {}: {reason}; restarting in {delay:?}", ctx.name());
                ctx.record_failure(&reason);
                ctx.set_run_state(RunState::Backoff);
                tokio::select! {
                    () = tokio::time::sleep(delay) => {}
                    () = stop_requested(&mut stop) => {
                        ctx.set_run_state(RunState::Stopped);
                        return;
                    }
                }
            }
        }
    }
}

/// resolves when a stop was requested or the supervisor is gone
async fn stop_requested(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|requested| *requested).await;
}

/// one process, from spawn to its end
async fn run_once(ctx: &Arc<Ctx>, stop: &mut watch::Receiver<bool>) -> RunEnd {
    ctx.shared.update(Outbox::rearm);
    let process = match ctx.launcher.launch(&ctx.plugin) {
        Ok(process) => process,
        Err(e) => return RunEnd::Failed(format!("cannot start: {e}")),
    };
    ctx.set_run_state(RunState::Starting);
    let Process {
        stdin,
        stdout,
        stderr,
        mut exit,
        signals,
    } = process;

    let (ready_tx, mut ready_rx) = oneshot::channel();
    let writer = Task(tokio::spawn(write_stdin(ctx.clone(), stdin)));
    let mut reader = Task(tokio::spawn(read_stdout(ctx.clone(), stdout, ready_tx)));
    let mut errors = Task(tokio::spawn(pump_stderr(ctx.clone(), stderr)));

    let hello_deadline = tokio::time::sleep(ctx.timings.hello_timeout);
    tokio::pin!(hello_deadline);
    let mut awaiting_ready = true;
    // each way out says whether the process is known to be gone (reaped)
    let (end, gone) = loop {
        tokio::select! {
            biased;
            how = &mut exit => {
                let how = how.unwrap_or_else(|_| "gone".to_string());
                break (RunEnd::Failed(format!("exited ({how})")), true);
            }
            () = stop_requested(stop) => {
                let gone = stop_gracefully(ctx, &signals, &mut exit).await;
                break (RunEnd::Stopped, gone);
            }
            answer = &mut ready_rx, if awaiting_ready => match answer {
                Ok(PROTOCOL) => {
                    awaiting_ready = false;
                    ctx.shared.update(Outbox::set_ready);
                    ctx.set_run_state(RunState::Running);
                    tracing::info!("plugin {}: ready", ctx.name());
                }
                Ok(other) => {
                    let gone = kill(ctx, &signals, &mut exit).await;
                    let reason = format!("answers protocol {other}, this mestro speaks {PROTOCOL}");
                    break (RunEnd::Fatal(reason), gone);
                }
                // the pipe closing usually means the process is dying:
                // give its exit notice a moment before blaming the pipe
                Err(_) => match tokio::time::timeout(ctx.timings.drain, &mut exit).await {
                    Ok(how) => {
                        let how = how.unwrap_or_else(|_| "gone".to_string());
                        let reason = format!("exited ({how}) before it was ready");
                        break (RunEnd::Failed(reason), true);
                    }
                    Err(_) => {
                        let gone = kill(ctx, &signals, &mut exit).await;
                        let reason = "closed stdout before it was ready".to_string();
                        break (RunEnd::Failed(reason), gone);
                    }
                },
            },
            () = &mut hello_deadline, if awaiting_ready => {
                let gone = kill(ctx, &signals, &mut exit).await;
                let reason = format!("no ready within {:?}", ctx.timings.hello_timeout);
                break (RunEnd::Failed(reason), gone);
            }
        }
    };

    // the last lines of a dead plugin (its stderr above all) still count
    if gone {
        for task in [&mut reader, &mut errors] {
            let _ = tokio::time::timeout(ctx.timings.drain, &mut task.0).await;
        }
    }
    drop(writer);
    end
}

/// `shutdown`, then SIGTERM, then SIGKILL, each after its grace;
/// whether the process is gone at the end
async fn stop_gracefully(
    ctx: &Ctx,
    signals: &mpsc::UnboundedSender<Signal>,
    exit: &mut oneshot::Receiver<String>,
) -> bool {
    ctx.shared.update(Outbox::request_shutdown);
    if tokio::time::timeout(ctx.timings.shutdown_grace, &mut *exit)
        .await
        .is_ok()
    {
        return true;
    }
    tracing::warn!(
        "plugin {}: still running after shutdown, SIGTERM",
        ctx.name()
    );
    let _ = signals.send(Signal::Term);
    if tokio::time::timeout(ctx.timings.term_grace, &mut *exit)
        .await
        .is_ok()
    {
        return true;
    }
    tracing::warn!("plugin {}: ignored SIGTERM, SIGKILL", ctx.name());
    kill(ctx, signals, exit).await
}

/// SIGKILL and wait for the exit; whether it came
async fn kill(
    ctx: &Ctx,
    signals: &mpsc::UnboundedSender<Signal>,
    exit: &mut oneshot::Receiver<String>,
) -> bool {
    let _ = signals.send(Signal::Kill);
    let gone = tokio::time::timeout(ctx.timings.kill_wait, &mut *exit)
        .await
        .is_ok();
    if !gone {
        tracing::error!("plugin {}: still not gone after SIGKILL", ctx.name());
    }
    gone
}

async fn write_line(
    stdin: &mut Box<dyn AsyncWrite + Send + Unpin>,
    message: &HostMessage,
) -> std::io::Result<()> {
    let line = encode_line(message).map_err(std::io::Error::other)?;
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await
}

/// `hello` first, then whatever the outbox holds, as it comes; a
/// write that blocks (a plugin not reading) blocks only this task
async fn write_stdin(ctx: Arc<Ctx>, mut stdin: Box<dyn AsyncWrite + Send + Unpin>) {
    let hello = HostMessage::Hello {
        protocol: PROTOCOL,
        mestro: ctx.mestro_version.clone(),
    };
    if write_line(&mut stdin, &hello).await.is_err() {
        return;
    }
    let mut last_state: Option<Instant> = None;
    loop {
        let wait_for_gap = last_state
            .map(|sent| ctx.timings.state_gap.saturating_sub(sent.elapsed()))
            .unwrap_or_default();
        match ctx.shared.take_next(wait_for_gap.is_zero()) {
            Some(message) => {
                if write_line(&mut stdin, &message).await.is_err() {
                    tracing::debug!("plugin {}: stdin closed", ctx.name());
                    return;
                }
                match message {
                    HostMessage::State(_) => last_state = Some(Instant::now()),
                    HostMessage::Shutdown => {
                        let _ = stdin.shutdown().await;
                        return;
                    }
                    _ => {}
                }
            }
            None if wait_for_gap.is_zero() => ctx.shared.changed().await,
            // a state is held back until the gap has passed
            None => tokio::select! {
                () = ctx.shared.changed() => {}
                () = tokio::time::sleep(wait_for_gap) => {}
            },
        }
    }
}

/// the plugin's messages; the first `ready` goes to `ready`
async fn read_stdout(
    ctx: Arc<Ctx>,
    stdout: Box<dyn AsyncRead + Send + Unpin>,
    ready: oneshot::Sender<u32>,
) {
    let mut lines = LineReader::new(BufReader::new(stdout));
    let mut ready = Some(ready);
    let mut throttle = Throttle::new(ctx.name());
    loop {
        match lines.next().await {
            Ok(Some(Line::Text(text))) => handle_line(&ctx, &text, &mut ready, &mut throttle),
            Ok(Some(Line::TooLong)) => {
                ctx.status().invalid_lines += 1;
                if throttle.admit() {
                    tracing::warn!("plugin {}: ignoring an overlong stdout line", ctx.name());
                }
            }
            Ok(None) => {
                tracing::debug!("plugin {}: stdout closed", ctx.name());
                return;
            }
            Err(e) => {
                tracing::warn!("plugin {}: reading stdout failed: {e}", ctx.name());
                return;
            }
        }
    }
}

fn handle_line(
    ctx: &Ctx,
    text: &str,
    ready: &mut Option<oneshot::Sender<u32>>,
    throttle: &mut Throttle,
) {
    if text.trim().is_empty() {
        return;
    }
    let name = ctx.name();
    match PluginMessage::parse_line(text) {
        Ok(PluginMessage::Ready { protocol }) => match ready.take() {
            Some(answer) => {
                let _ = answer.send(protocol);
            }
            None => tracing::debug!("plugin {name}: repeated ready ignored"),
        },
        Ok(PluginMessage::Command { cmd }) => ctx.accept_command(&cmd, throttle),
        Ok(PluginMessage::Log { level, msg }) => {
            if throttle.admit() {
                let msg = clip(&msg);
                match level {
                    LogLevel::Info => tracing::info!("plugin {name}: {msg}"),
                    LogLevel::Warn => tracing::warn!("plugin {name}: {msg}"),
                    LogLevel::Error => tracing::error!("plugin {name}: {msg}"),
                }
            }
        }
        Err(LineError::UnknownType(kind)) => ctx.note_unknown_type(&kind),
        Err(e) => {
            ctx.status().invalid_lines += 1;
            if throttle.admit() {
                tracing::warn!("plugin {name}: ignoring a line ({e}): {}", clip(text));
            }
        }
    }
}

/// stderr into mestro's log, one line each, prefixed with the plugin
async fn pump_stderr(ctx: Arc<Ctx>, stderr: Box<dyn AsyncRead + Send + Unpin>) {
    let mut lines = LineReader::new(BufReader::new(stderr));
    let mut throttle = Throttle::new(ctx.name());
    loop {
        match lines.next().await {
            Ok(Some(Line::Text(text))) => {
                if throttle.admit() {
                    tracing::info!("plugin {}: {}", ctx.name(), clip(&text));
                }
            }
            Ok(Some(Line::TooLong)) => {
                if throttle.admit() {
                    tracing::info!("plugin {}: (an overlong stderr line)", ctx.name());
                }
            }
            Ok(None) | Err(_) => return,
        }
    }
}
