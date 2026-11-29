//! A plugin that spams its output must not fill mestro's log (on
//! the image /tmp is RAM): each reader admits a few lines per
//! second and counts the rest.

use std::time::Duration;
use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(1);
const LINES_PER_WINDOW: u32 = 20;

pub(super) struct Throttle {
    plugin: String,
    window_start: Instant,
    admitted: u32,
    suppressed: u32,
}

impl Throttle {
    pub(super) fn new(plugin: &str) -> Self {
        Self {
            plugin: plugin.to_string(),
            window_start: Instant::now(),
            admitted: 0,
            suppressed: 0,
        }
    }

    /// whether a line may be logged now; the first line of a new
    /// window reports what the last one dropped
    pub(super) fn admit(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.window_start) >= WINDOW {
            if self.suppressed > 0 {
                tracing::warn!(
                    "plugin {}: {} log lines suppressed",
                    self.plugin,
                    self.suppressed
                );
            }
            self.window_start = now;
            self.admitted = 0;
            self.suppressed = 0;
        }
        if self.admitted < LINES_PER_WINDOW {
            self.admitted += 1;
            true
        } else {
            self.suppressed += 1;
            false
        }
    }
}
