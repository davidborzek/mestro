//! The seam between the supervisor and the operating system: one
//! running plugin as pipes, an exit notice and a signal sender. The
//! real launcher spawns the plugin's executable as the leader of its
//! own process group and signals the whole group, so a wrapper script
//! that starts the real plugin without `exec` leaves nothing behind;
//! the unit tests launch in-memory fakes, which keeps every timing
//! rule testable under paused time.
//!
//! The invariant that keeps a group signal safe: **the leader stays
//! unreaped until the last group signal has been sent.** A zombie
//! leader still owns its pid, and Linux hands out no pid that is the
//! id of an existing group, so `kill(-pgid)` cannot reach a stranger.
//! That is why the leader's exit is only *observed* (`waitid` with
//! `WNOWAIT | WNOHANG`, polled from the async task itself every few
//! milliseconds and right after each signal — never from a blocking
//! thread, which a leader surviving SIGKILL would pin and stall the
//! runtime's shutdown), then the group is killed, and only then is the
//! leader reaped by `Child::wait`. The `Child` we own is the single reaper:
//! tokio reaps only through the `Child` (and, after a drop, its orphan
//! queue), never on its own.

use crate::manifest::Plugin;
use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

/// the signal numbers on every unix we run on
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signal {
    /// ask it to exit (SIGTERM)
    Term,
    /// make it exit (SIGKILL)
    Kill,
}

pub(crate) struct Process {
    pub(crate) stdin: Box<dyn AsyncWrite + Send + Unpin>,
    pub(crate) stdout: Box<dyn AsyncRead + Send + Unpin>,
    pub(crate) stderr: Box<dyn AsyncRead + Send + Unpin>,
    /// resolves with a description once the process is gone and
    /// reaped; a dropped sender means the same
    pub(crate) exit: oneshot::Receiver<String>,
    /// dropping this kills the process
    pub(crate) signals: mpsc::UnboundedSender<Signal>,
}

pub(crate) trait Launch: Send + Sync + 'static {
    fn launch(&self, plugin: &Plugin) -> std::io::Result<Process>;
}

/// kill(2) with a negative pid signals the whole group; only called
/// while the leader is unreaped (see the module doc)
fn signal_group(pgid: i32, signal: i32) {
    let _ = mestro_os::signal(-pgid, signal);
}

/// how a signal reaches a group: `(pgid, signal)`
pub(crate) type GroupSignal = Arc<dyn Fn(i32, i32) + Send + Sync>;

/// the leader's exit state, polled: `None` = still running,
/// `Some(true)` = exited and unreaped, `Some(false)` = not observable
pub(crate) type ExitCheck = Arc<dyn Fn(i32) -> Option<bool> + Send + Sync>;

/// how often the leader's exit is polled: `waitid` with NOHANG is a
/// cheap syscall, and polling from the async task keeps it cancellable
/// (a blocking thread would be pinned forever by a leader that
/// survives SIGKILL)
const EXIT_POLL: Duration = Duration::from_millis(50);

fn leader_exited(pid: i32) -> Option<bool> {
    let Some(pid) = Pid::from_raw(pid) else {
        return Some(false);
    };
    match waitid(
        WaitId::Pid(pid),
        WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG,
    ) {
        Ok(Some(_)) => Some(true),
        Ok(None) => None,
        Err(rustix::io::Errno::INTR) => None,
        Err(_) => Some(false),
    }
}

/// SIGKILLs the group when dropped while armed: the safety net for a
/// reaper task that is dropped (the runtime going down) before it ran
/// its final kill. Disarmed once the group has been cleaned up. Owned
/// beside the `Child` and declared before it, so it drops first: the
/// kill happens while the leader is still unreaped.
struct GroupGuard {
    pgid: Option<i32>,
    signal: GroupSignal,
}

impl GroupGuard {
    fn kill_and_disarm(&mut self) {
        if let Some(pgid) = self.pgid.take() {
            (self.signal)(pgid, SIGKILL);
        }
    }

    /// no group signal may follow (the leader's number is not ours any more)
    fn disarm(&mut self) {
        self.pgid = None;
    }
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        self.kill_and_disarm();
    }
}

/// the leader: the guard first, then the child (field drop order)
struct Leader {
    guard: GroupGuard,
    child: tokio::process::Child,
}

/// the leader's exit state: `None` = still running, `Some(true)` =
/// exited and unreaped (a zombie: its number is still ours),
/// `Some(false)` = not observable (an unusable pid)
fn exit_state(pid: Option<i32>, exit_check: &ExitCheck) -> Option<bool> {
    match pid {
        Some(pid) => exit_check(pid),
        None => Some(false),
    }
}

/// spawns the plugin's executable in its own directory and its own
/// process group
pub(crate) struct ProcessLauncher {
    signal: GroupSignal,
    exit_check: ExitCheck,
}

impl ProcessLauncher {
    pub(crate) fn new() -> Self {
        Self {
            signal: Arc::new(signal_group),
            exit_check: Arc::new(leader_exited),
        }
    }

    /// a launcher whose leader's exit is observed through
    /// `exit_check` (tests simulate a process that never exits)
    #[cfg(test)]
    pub(crate) fn with_exit_check(exit_check: ExitCheck) -> Self {
        Self {
            signal: Arc::new(signal_group),
            exit_check,
        }
    }

    /// a launcher whose group signals go through `signal` (tests watch
    /// the order of events around them)
    #[cfg(test)]
    pub(crate) fn with_signal(signal: GroupSignal) -> Self {
        Self {
            signal,
            exit_check: Arc::new(leader_exited),
        }
    }
}

impl Launch for ProcessLauncher {
    fn launch(&self, plugin: &Plugin) -> std::io::Result<Process> {
        let mut child = tokio::process::Command::new(plugin.exec_path())
            .current_dir(&plugin.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // its own group (pgid = its pid): signals reach the
            // plugin's descendants, mestro's group is left alone
            .process_group(0)
            // the last resort when the owning task is dropped
            .kill_on_drop(true)
            .spawn()?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(std::io::Error::other("the child's pipes are missing"));
        };
        // the group id is the leader's pid; never 0 or init's
        let pid = child
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .filter(|pid| *pid > 1);
        let signal_fn = self.signal.clone();
        let exit_check = self.exit_check.clone();
        let mut leader = Leader {
            guard: GroupGuard {
                pgid: pid,
                signal: signal_fn.clone(),
            },
            child,
        };
        let (exit_tx, exit) = oneshot::channel();
        let (signals, mut signal_rx) = mpsc::unbounded_channel();

        // the one owner of the child: it signals the group, sees the
        // leader exit, kills what is left of the group, and only then
        // reaps; a dropped `signals` sender kills the group
        tokio::spawn(async move {
            let mut listening = true;
            // the leader's exit, observed but never consumed: polled
            // from this very task. The first tick fires at once, so a
            // short-lived leader is seen immediately.
            let mut poll = tokio::time::interval(EXIT_POLL);
            let observed = loop {
                tokio::select! {
                    biased;
                    signal = signal_rx.recv(), if listening => {
                        let signal = match signal {
                            Some(Signal::Term) => SIGTERM,
                            Some(Signal::Kill) => SIGKILL,
                            None => {
                                listening = false;
                                SIGKILL
                            }
                        };
                        match leader.guard.pgid {
                            Some(pgid) => signal_fn(pgid, signal),
                            None if signal == SIGKILL => {
                                let _ = leader.child.start_kill();
                            }
                            None => {}
                        }
                        // the signal may have ended it: look at once
                        if let Some(exited) = exit_state(pid, &exit_check) {
                            break exited;
                        }
                    }
                    _ = poll.tick() => {
                        if let Some(exited) = exit_state(pid, &exit_check) {
                            break exited;
                        }
                    }
                }
            };
            if observed {
                // the leader is a zombie, its number still ours: whatever
                // it left running dies with its group
                leader.guard.kill_and_disarm();
            } else {
                // nothing was observed, so nothing may be signalled
                leader.guard.disarm();
            }
            // only now is the leader reaped
            let status = leader.child.wait().await;
            let _ = exit_tx.send(match status {
                Ok(status) => status.to_string(),
                Err(e) => format!("wait failed: {e}"),
            });
        });

        Ok(Process {
            stdin: Box::new(stdin),
            stdout: Box::new(stdout),
            stderr: Box::new(stderr),
            exit,
            signals,
        })
    }
}
