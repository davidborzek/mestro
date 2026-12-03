//! What of a plugin's output reaches mestro's log. On the image the
//! log is a file in RAM (/tmp) that only rotates at boot, so a plugin
//! must not be able to fill it: lines pass a per-second window shared
//! by everything the plugin prints (log messages, stderr, complaints
//! about its stdout), and a budget for the whole mestro lifetime ends
//! even a slow, endless flood. The gate belongs to the plugin's name,
//! not to a run, so restarts and stop/start cycles do not refill it.

use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(1);
const LINES_PER_WINDOW: u32 = 20;

pub(super) struct LogGate {
    plugin: String,
    budget: u32,
    inner: Mutex<Counters>,
}

struct Counters {
    window_start: Instant,
    in_window: u32,
    suppressed: u32,
    forwarded: u32,
    exhausted: bool,
}

impl LogGate {
    pub(super) fn new(plugin: &str, budget: u32) -> Self {
        Self {
            plugin: plugin.to_string(),
            budget,
            inner: Mutex::new(Counters {
                window_start: Instant::now(),
                in_window: 0,
                suppressed: 0,
                forwarded: 0,
                exhausted: false,
            }),
        }
    }

    /// whether a line may be logged now; the first line of a new
    /// window reports what the last one dropped, the first line past
    /// the budget says that the rest is gone
    pub(super) fn admit(&self) -> bool {
        // plain counters: a poisoned gate is still consistent
        let mut counters = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if counters.exhausted {
            return false;
        }
        if counters.forwarded >= self.budget {
            counters.exhausted = true;
            tracing::warn!(
                "plugin {}: further output suppressed (budget of {} lines used up)",
                self.plugin,
                self.budget
            );
            return false;
        }
        let now = Instant::now();
        if now.duration_since(counters.window_start) >= WINDOW {
            if counters.suppressed > 0 {
                tracing::warn!(
                    "plugin {}: {} log lines suppressed",
                    self.plugin,
                    counters.suppressed
                );
            }
            counters.window_start = now;
            counters.in_window = 0;
            counters.suppressed = 0;
        }
        if counters.in_window < LINES_PER_WINDOW {
            counters.in_window += 1;
            counters.forwarded += 1;
            true
        } else {
            counters.suppressed += 1;
            false
        }
    }
}
