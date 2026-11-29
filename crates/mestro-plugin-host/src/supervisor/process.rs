//! The seam between the supervisor and the operating system: one
//! running plugin as pipes, an exit notice and a signal sender. The
//! real launcher spawns the plugin's executable; the unit tests
//! launch in-memory fakes, which keeps every timing rule testable
//! under paused time.

use crate::manifest::Plugin;
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

/// SIGTERM's number on every unix we run on
const SIGTERM: i32 = 15;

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

/// spawns the plugin's executable in its own directory
pub(crate) struct ProcessLauncher;

impl Launch for ProcessLauncher {
    fn launch(&self, plugin: &Plugin) -> std::io::Result<Process> {
        let mut child = tokio::process::Command::new(plugin.exec_path())
            .current_dir(&plugin.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // the last resort when the owning task is dropped
            .kill_on_drop(true)
            .spawn()?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(std::io::Error::other("the child's pipes are missing"));
        };
        let (exit_tx, exit) = oneshot::channel();
        let (signals, mut signal_rx) = mpsc::unbounded_channel();

        // the one owner of the child: it signals it and reaps it, so
        // no zombie outlives its run, and a dropped `signals` sender
        // kills it
        tokio::spawn(async move {
            let mut listening = true;
            let status = loop {
                tokio::select! {
                    status = child.wait() => break status,
                    signal = signal_rx.recv(), if listening => match signal {
                        Some(Signal::Term) => {
                            // `id()` is None once the child is reaped, so a
                            // recycled pid is never signalled
                            if let Some(pid) = child.id().and_then(|pid| i32::try_from(pid).ok()) {
                                let _ = mestro_os::signal(pid, SIGTERM);
                            }
                        }
                        Some(Signal::Kill) => {
                            let _ = child.start_kill();
                        }
                        None => {
                            listening = false;
                            let _ = child.start_kill();
                        }
                    },
                }
            };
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
