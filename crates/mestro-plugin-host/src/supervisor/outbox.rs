//! What waits to be written to one plugin's stdin: at most the
//! latest `config`, the latest `state` and a `shutdown` — never a
//! growing queue, so a plugin that stops reading cannot grow
//! mestro's memory. A newer `state` replaces the older one (drop
//! oldest); a `config` carries the plugin's full values, so a newer
//! one supersedes an unsent older one without losing anything. Order
//! on the wire: `shutdown`, `config`, `state`; the last two only
//! after the plugin answered `hello`.

use mestro_ipc::plugin::{ConfigValues, HostMessage, StateFrame};
use std::sync::Mutex;
use tokio::sync::Notify;

#[derive(Default)]
pub(super) struct Outbox {
    ready: bool,
    config: Option<ConfigValues>,
    config_pending: bool,
    state: Option<StateFrame>,
    state_pending: bool,
    shutdown: bool,
    shutdown_sent: bool,
}

impl Outbox {
    pub(super) fn set_config(&mut self, values: ConfigValues) {
        if self.config.as_ref() != Some(&values) {
            self.config = Some(values);
            self.config_pending = true;
        }
    }

    pub(super) fn set_state(&mut self, frame: StateFrame) {
        if self.state.as_ref() != Some(&frame) {
            self.state = Some(frame);
            self.state_pending = true;
        }
    }

    /// the plugin answered `hello`: config and state may flow
    pub(super) fn set_ready(&mut self) {
        self.ready = true;
    }

    /// a new process starts from nothing: it gets the latest config
    /// and state again, after its own `hello`
    pub(super) fn rearm(&mut self) {
        self.ready = false;
        self.config_pending = self.config.is_some();
        self.state_pending = self.state.is_some();
        self.shutdown = false;
        self.shutdown_sent = false;
    }

    pub(super) fn request_shutdown(&mut self) {
        self.shutdown = true;
    }

    /// the next message to write; a `state` only when `state_allowed`
    /// (the writer spaces them out), it stays queued otherwise
    pub(super) fn next(&mut self, state_allowed: bool) -> Option<HostMessage> {
        if self.shutdown {
            return (!std::mem::replace(&mut self.shutdown_sent, true))
                .then_some(HostMessage::Shutdown);
        }
        if !self.ready {
            return None;
        }
        if self.config_pending {
            self.config_pending = false;
            if let Some(values) = self.config.clone() {
                return Some(HostMessage::Config { values });
            }
        }
        if self.state_pending && state_allowed {
            self.state_pending = false;
            return self.state.clone().map(HostMessage::State);
        }
        None
    }

    /// how many messages wait
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        usize::from(self.config_pending)
            + usize::from(self.state_pending)
            + usize::from(self.shutdown && !self.shutdown_sent)
    }
}

/// one plugin's outbox plus the writer's wake-up
#[derive(Default)]
pub(super) struct Shared {
    outbox: Mutex<Outbox>,
    wake: Notify,
}

impl Shared {
    /// change the outbox and wake the writer (a stored permit, so a
    /// wake-up before the writer waits is not lost)
    pub(super) fn update<T>(&self, change: impl FnOnce(&mut Outbox) -> T) -> T {
        let result = change(&mut self.lock());
        self.wake.notify_one();
        result
    }

    pub(super) fn take_next(&self, state_allowed: bool) -> Option<HostMessage> {
        self.lock().next(state_allowed)
    }

    #[cfg(test)]
    pub(super) fn queued(&self) -> usize {
        self.lock().len()
    }

    pub(super) async fn changed(&self) {
        self.wake.notified().await;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Outbox> {
        // a poisoned outbox is still a consistent one: every
        // operation on it is a plain assignment
        self.outbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
