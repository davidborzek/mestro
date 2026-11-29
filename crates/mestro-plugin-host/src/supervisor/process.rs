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
//! `WNOWAIT`), then the group is killed, and only then is the leader
//! reaped by `Child::wait`. The `Child` we own is the single reaper:
//! tokio reaps only through the `Child` (and, after a drop, its orphan
//! queue), never on its own.

use crate::manifest::Plugin;
use rustix::process::{waitid, Pid, WaitId, WaitIdOptions};
use std::process::Stdio;
use std::sync::Arc;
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

/// block until `pid` has exited, WITHOUT reaping it; whether it did
fn wait_for_exit_without_reaping(pid: i32) -> bool {
    let Some(pid) = Pid::from_raw(pid) else {
        return false;
    };
    loop {
        match waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
        ) {
            Ok(_) => return true,
            Err(rustix::io::Errno::INTR) => {}
            Err(_) => return false,
        }
    }
}

/// spawns the plugin's executable in its own directory and its own
/// process group
pub(crate) struct ProcessLauncher {
    signal: GroupSignal,
}

impl ProcessLauncher {
    pub(crate) fn new() -> Self {
        Self {
            signal: Arc::new(signal_group),
        }
    }

    /// a launcher whose group signals go through `signal` (tests watch
    /// the order of events around them)
    #[cfg(test)]
    pub(crate) fn with_signal(signal: GroupSignal) -> Self {
        Self { signal }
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
        let mut leader = Leader {
            guard: GroupGuard {
                pgid: pid,
                signal: signal_fn.clone(),
            },
            child,
        };
        let (exit_tx, exit) = oneshot::channel();
        let (signals, mut signal_rx) = mpsc::unbounded_channel();

        // the leader's exit, observed but not consumed; the blocking
        // thread ends with the leader (or at once for an unusable pid)
        let (seen_tx, mut seen) = oneshot::channel::<bool>();
        match pid {
            Some(pid) => {
                tokio::task::spawn_blocking(move || {
                    let _ = seen_tx.send(wait_for_exit_without_reaping(pid));
                });
            }
            None => {
                let _ = seen_tx.send(false);
            }
        }

        // the one owner of the child: it signals the group, sees the
        // leader exit, kills what is left of the group, and only then
        // reaps; a dropped `signals` sender kills the group
        tokio::spawn(async move {
            let mut listening = true;
            let observed = loop {
                tokio::select! {
                    // the blocking thread (a closed channel means it died)
                    exited = &mut seen => break exited.unwrap_or(false),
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
