//! The seam between the supervisor and the operating system: one
//! running plugin as pipes, an exit notice and a signal sender. The
//! real launcher spawns the plugin's executable as the leader of its
//! own process group and signals the whole group, so a wrapper script
//! that starts the real plugin without `exec` leaves nothing behind;
//! the unit tests launch in-memory fakes, which keeps every timing
//! rule testable under paused time.

use crate::manifest::Plugin;
use std::process::Stdio;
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

/// kill(2) with a negative pid signals the whole group. Linux never
/// hands out a pid that is still the id of a live group, so while the
/// leader is unreaped (or a descendant lives) this cannot hit a stranger
fn signal_group(pgid: i32, signal: i32) {
    let _ = mestro_os::signal(-pgid, signal);
}

/// SIGKILLs the group when dropped while armed: the safety net for a
/// reaper task that is dropped (the runtime going down) before it ran
/// its final kill. Disarmed once the group has been cleaned up, so a
/// recycled pid is never signalled.
struct GroupGuard(Option<i32>);

impl GroupGuard {
    fn kill_and_disarm(&mut self) {
        if let Some(pgid) = self.0.take() {
            signal_group(pgid, SIGKILL);
        }
    }
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        self.kill_and_disarm();
    }
}

/// spawns the plugin's executable in its own directory and its own
/// process group
pub(crate) struct ProcessLauncher;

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
        let pgid = child
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .filter(|pid| *pid > 1);
        let mut guard = GroupGuard(pgid);
        let (exit_tx, exit) = oneshot::channel();
        let (signals, mut signal_rx) = mpsc::unbounded_channel();

        // the one owner of the child: it signals the group and reaps
        // the leader, so no zombie outlives its run; a dropped
        // `signals` sender kills the group
        tokio::spawn(async move {
            let mut listening = true;
            let status = loop {
                tokio::select! {
                    status = child.wait() => break status,
                    signal = signal_rx.recv(), if listening => {
                        let signal = match signal {
                            Some(Signal::Term) => SIGTERM,
                            Some(Signal::Kill) => SIGKILL,
                            None => {
                                listening = false;
                                SIGKILL
                            }
                        };
                        match pgid {
                            Some(pgid) => signal_group(pgid, signal),
                            None if signal == SIGKILL => {
                                let _ = child.start_kill();
                            }
                            None => {}
                        }
                    }
                }
            };
            // the leader is reaped, a crash or a normal exit: whatever
            // it left running dies with its group
            guard.kill_and_disarm();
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
