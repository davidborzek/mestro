#![allow(clippy::unwrap_used, clippy::expect_used)]
// test harness helpers: a panic fails the test loudly, which is
// exactly what a test wants

//! The discovery registry's bounds: one process (this test binary's
//! own — the registry is process-global, so these scenarios share it
//! deliberately, in sequence), one test function, so the counts are
//! deterministic. The lib tests only ever register a handful of keys;
//! only here is the registry pushed past its per-key budget and its
//! global cap.

use mestro_plugin_host::manifest::{discover, Manifest};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// the bounds the implementation must uphold; the test pins the
/// behavior, these only make the expected counts readable
const PER_KEY_BUDGET: usize = 8;
const TRACKED_KEYS: usize = 256;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<String>>>);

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
        self.0 .0.lock().unwrap().push(message.0);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

impl Captured {
    fn containing(&self, needle: &str) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.contains(needle))
            .cloned()
            .collect()
    }

    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

fn install(root: &Path, name: &str, manifest: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.toml"), manifest).unwrap();
    let run = dir.join("run");
    std::fs::write(&run, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_discovery_registry_is_bounded_per_key_and_globally() {
    let (log, _guard) = {
        let captured = Captured::default();
        let guard = tracing::subscriber::set_default(Capture(captured.clone()));
        (captured, guard)
    };
    let root = tempfile::tempdir().unwrap();

    // --- one dir whose error text changes on every discovery -------
    // (the manifest's name differs from the directory, and both
    // rotate): a budget, not a growing log
    install(
        root.path(),
        "budget",
        "name = \"budget\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n",
    );
    for n in 0..1000 {
        let manifest =
            format!("name = \"bad{n}\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n");
        std::fs::write(root.path().join("budget/plugin.toml"), manifest).unwrap();
        discover(root.path());
    }
    assert_eq!(
        log.containing("skipped").len(),
        PER_KEY_BUDGET,
        "one line per budgeted diagnostic, then silence"
    );
    assert_eq!(
        log.containing("further manifest problems suppressed").len(),
        1
    );
    let (keys, texts) = mestro_plugin_host::manifest::diagnostic_registry_size();
    assert_eq!(keys, 1, "one dir tracked");
    assert_eq!(texts, PER_KEY_BUDGET, "nothing stored past the budget");

    // --- a second key: rotating unknown keys in a valid manifest ---
    for n in 0..1000 {
        let manifest = format!(
            "name = \"spinner\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\nunknown{n} = 1\n"
        );
        Manifest::parse(&manifest, "spinner").unwrap();
    }
    assert_eq!(
        log.containing("unknown manifest keys").len(),
        PER_KEY_BUDGET,
        "the budget, then suppression"
    );
    assert_eq!(
        log.containing("further manifest problems suppressed").len(),
        2
    );

    // --- the global cap: more dirs than the registry tracks --------
    for n in 0..300 {
        install(
            root.path(),
            &format!("cap-{n:03}"),
            "name = \"wrong\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n",
        );
    }
    let before_skipped = log.containing("skipped").len();
    discover(root.path());
    let skipped = log.containing("skipped").len() - before_skipped;
    // the registry held 2 keys; it fills to TRACKED_KEYS, then one
    // global suppression line, then silence
    assert_eq!(skipped, TRACKED_KEYS - 2, "one line per tracked dir");
    assert_eq!(
        log.containing("further ones suppressed").len(),
        1,
        "the cap is announced once"
    );
    // and re-discovering changes nothing
    let settled = log.len();
    discover(root.path());
    assert_eq!(log.len(), settled);
    let (keys, texts) = mestro_plugin_host::manifest::diagnostic_registry_size();
    assert_eq!(keys, TRACKED_KEYS, "never more keys than the cap");
    assert_eq!(
        texts,
        PER_KEY_BUDGET * 2 + (TRACKED_KEYS - 2),
        "each tracked key holds at most its budget"
    );
}
