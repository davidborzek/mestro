//! When a failed reconnect becomes the visible banner: a healthy
//! connection that drops (a server restart, a WiFi roam) usually
//! comes back within seconds, so transient failures surface only
//! once they outlast a grace window. Failures a retry never heals
//! (a rejected token) show at once. The boot is startup.rs's job.

use std::time::{Duration, Instant};

/// how long transient failures stay quiet after a healthy
/// connection dropped
pub const GRACE: Duration = Duration::from_secs(30);

pub struct BannerGate {
    quiet_until: Instant,
}

impl BannerGate {
    pub fn new(now: Instant) -> Self {
        Self {
            quiet_until: now + GRACE,
        }
    }

    /// a failed attempt: whether the banner shows now
    pub fn on_failure(&self, now: Instant, heals_on_retry: bool) -> bool {
        !heals_on_retry || now >= self.quiet_until
    }

    /// real events flow: a later drop gets a fresh grace window
    /// (a server restart, a WiFi roam)
    pub fn on_connected(&mut self, now: Instant) {
        self.quiet_until = now + GRACE;
    }
}

/// What the provider banner says: a connection failure while not
/// connected, else the notice that the matched player is unavailable
/// on the server. The two are separate states — an ordinary event
/// clears the failure but never the player notice, and a failure
/// never erases it (it shows again after the reconnect).
#[derive(Default)]
pub struct BannerText {
    failure: String,
    player_unavailable: Option<String>,
}

impl BannerText {
    pub fn set_failure(&mut self, message: &str) {
        self.failure = message.to_string();
    }

    pub fn clear_failure(&mut self) {
        self.failure.clear();
    }

    /// the matched player's name while it is unavailable, None once
    /// it is back or another player is matched
    pub fn set_player_unavailable(&mut self, player: Option<String>) {
        self.player_unavailable = player;
    }

    /// the unavailable matched player's own name (not the configured
    /// one — it may be auto-picked); None while it is available
    pub fn unavailable_name(&self) -> Option<&str> {
        self.player_unavailable.as_deref()
    }

    /// the banner text, "" = nothing to show
    pub fn text(&self) -> String {
        if !self.failure.is_empty() {
            return self.failure.clone();
        }
        self.player_unavailable
            .as_ref()
            .map(|name| format!("Player “{name}” is unavailable in Music Assistant"))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_notice_shows_once_connected() {
        let mut banner = BannerText::default();
        assert_eq!(banner.text(), "");
        banner.set_player_unavailable(Some("Living Room".into()));
        assert_eq!(
            banner.text(),
            "Player “Living Room” is unavailable in Music Assistant"
        );
        assert_eq!(banner.unavailable_name(), Some("Living Room"));
    }

    #[test]
    fn ordinary_events_do_not_clear_the_player_notice() {
        let mut banner = BannerText::default();
        banner.set_player_unavailable(Some("Living Room".into()));
        // what the core loop does on every first event after a failure
        banner.clear_failure();
        banner.clear_failure();
        assert!(banner.text().contains("Living Room"));
    }

    #[test]
    fn recovery_or_a_switch_clears_the_player_notice() {
        let mut banner = BannerText::default();
        banner.set_player_unavailable(Some("Living Room".into()));
        banner.set_player_unavailable(None);
        assert_eq!(banner.text(), "");
        assert_eq!(banner.unavailable_name(), None);
    }

    #[test]
    fn a_connection_failure_shows_over_the_notice_and_the_notice_returns() {
        let mut banner = BannerText::default();
        banner.set_player_unavailable(Some("Living Room".into()));
        banner.set_failure("Music Assistant unreachable: connect timeout");
        assert_eq!(
            banner.text(),
            "Music Assistant unreachable: connect timeout"
        );
        banner.clear_failure();
        assert!(banner.text().contains("Living Room"));
    }

    #[test]
    fn boot_failures_stay_quiet_within_the_grace_window() {
        let start = Instant::now();
        let gate = BannerGate::new(start);
        assert!(!gate.on_failure(start, true));
        assert!(!gate.on_failure(start + Duration::from_secs(5), true));
    }

    #[test]
    fn failures_past_the_grace_window_show() {
        let start = Instant::now();
        let gate = BannerGate::new(start);
        assert!(gate.on_failure(start + GRACE, true));
    }

    #[test]
    fn a_rejected_token_shows_at_once() {
        let start = Instant::now();
        let gate = BannerGate::new(start);
        assert!(gate.on_failure(start, false));
    }

    #[test]
    fn a_drop_after_a_connection_gets_a_fresh_window() {
        let start = Instant::now();
        let mut gate = BannerGate::new(start);
        let later = start + Duration::from_secs(600);
        gate.on_connected(later);
        assert!(!gate.on_failure(later + Duration::from_secs(5), true));
        assert!(gate.on_failure(later + GRACE, true));
    }
}
