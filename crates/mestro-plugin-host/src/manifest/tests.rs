use super::*;
use mestro_ipc::command::Command;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

const GPIO: &str = r#"
name = "gpio"
version = "0.1.0"
description = "Rotary encoder, buttons and a power output on the GPIO header"
exec = "mestro-gpio"
protocol = 1
devices = ["/dev/gpiochip0"]

[[setting]]
key = "volume.pin-a"
label = "Encoder pin A"
kind = { type = "number", min = 0, max = 27, step = 1 }

[[setting]]
key = "volume.enable"
label = "Encoder"
help = "Turn the knob for volume"
kind = { type = "bool" }

[[setting]]
key = "output.follows"
label = "Output follows"
kind = { type = "choice", options = [
  { value = "powered", label = "Powered" },
  { value = "playing", label = "Playing" },
] }

[[setting]]
key = "button.1.short"
label = "Button 1, short press"
kind = { type = "command" }

[[setting]]
key = "name"
label = "Name"
kind = { type = "text" }
"#;

fn parse(text: &str) -> Result<Manifest, ManifestError> {
    Manifest::parse(text, "gpio")
}

fn rejected(text: &str) -> String {
    match parse(text) {
        Ok(manifest) => panic!("accepted: {manifest:?}"),
        Err(error) => error.to_string(),
    }
}

/// a minimal manifest with the given extra lines appended
fn minimal(extra: &str) -> String {
    format!("name = \"gpio\"\nversion = \"0.1.0\"\nexec = \"run\"\nprotocol = 1\n{extra}")
}

#[test]
fn a_full_manifest_parses() {
    let manifest = parse(GPIO).unwrap();
    assert_eq!(manifest.name, "gpio");
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.exec, "mestro-gpio");
    assert_eq!(manifest.protocol, 1);
    assert_eq!(manifest.devices, ["/dev/gpiochip0"]);
    let keys: Vec<&str> = manifest.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "volume.pin-a",
            "volume.enable",
            "output.follows",
            "button.1.short",
            "name"
        ]
    );
    assert_eq!(
        manifest.settings[0].kind,
        SettingKind::Number {
            min: 0.0,
            max: 27.0,
            step: 1.0,
            unit: None
        }
    );
    assert_eq!(manifest.settings[1].kind, SettingKind::Bool);
    assert_eq!(
        manifest.settings[1].help.as_deref(),
        Some("Turn the knob for volume")
    );
    assert_eq!(manifest.settings[4].kind, SettingKind::Text);
    let SettingKind::Choice { options } = &manifest.settings[2].kind else {
        panic!("choice expected");
    };
    assert_eq!(options.len(), 2);
    assert_eq!(options[1].value, "playing");
    assert_eq!(options[1].label, "Playing");
}

#[test]
fn a_manifest_without_settings_or_devices_parses() {
    let manifest = parse(&minimal("")).unwrap();
    assert!(manifest.settings.is_empty());
    assert!(manifest.devices.is_empty());
    assert_eq!(manifest.description, "");
}

#[test]
fn an_unknown_top_level_key_is_accepted() {
    let manifest = parse(&minimal(
        "homepage = \"https://example.org\"\n[tuning]\nx = 1\n",
    ));
    assert!(manifest.is_ok(), "{manifest:?}");
}

#[test]
fn a_missing_exec_is_rejected() {
    let text = "name = \"gpio\"\nversion = \"0.1.0\"\nprotocol = 1\n";
    assert!(rejected(text).contains("exec"), "{}", rejected(text));
}

#[test]
fn an_exec_must_stay_inside_the_plugin_dir() {
    for exec in ["", "/bin/sh", "../evil", "bin/../../evil"] {
        let text = format!("name = \"gpio\"\nversion = \"0.1.0\"\nexec = {exec:?}\nprotocol = 1\n");
        let message = rejected(&text);
        assert!(message.contains("exec"), "{exec:?}: {message}");
    }
    assert!(
        parse("name = \"gpio\"\nversion = \"0.1.0\"\nexec = \"bin/run\"\nprotocol = 1\n").is_ok()
    );
}

#[test]
fn a_missing_version_is_rejected() {
    let text = "name = \"gpio\"\nexec = \"run\"\nprotocol = 1\n";
    assert!(rejected(text).contains("version"), "{}", rejected(text));
    let text = "name = \"gpio\"\nversion = \"\"\nexec = \"run\"\nprotocol = 1\n";
    assert!(rejected(text).contains("version"));
}

#[test]
fn a_protocol_other_than_ours_is_rejected() {
    let text = "name = \"gpio\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 2\n";
    let message = rejected(text);
    assert!(message.contains("protocol 2"), "{message}");
    assert!(message.contains(&format!("speaks {}", mestro_ipc::plugin::PROTOCOL)));
    let text = "name = \"gpio\"\nversion = \"1\"\nexec = \"run\"\n";
    assert!(rejected(text).contains("protocol"));
}

#[test]
fn the_name_must_be_the_directory_name() {
    let message = Manifest::parse(&minimal(""), "other")
        .unwrap_err()
        .to_string();
    assert!(
        message.contains("gpio") && message.contains("other"),
        "{message}"
    );
}

#[test]
fn a_name_must_be_a_plain_lowercase_word() {
    for bad in ["", "GPIO", "a.b", "a b", "a/b", "-x"] {
        let text = format!("name = {bad:?}\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n");
        assert!(Manifest::parse(&text, bad).is_err(), "{bad:?}");
    }
    let text = "name = \"cxa-amp_2\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n";
    assert!(Manifest::parse(text, "cxa-amp_2").is_ok());
}

#[test]
fn broken_toml_is_rejected_with_a_message() {
    assert!(rejected("name = ").contains("plugin.toml"));
}

fn setting(key: &str, kind: &str) -> String {
    minimal(&format!(
        "[[setting]]\nkey = {key:?}\nlabel = \"L\"\nkind = {kind}\n"
    ))
}

#[test]
fn a_duplicate_key_is_rejected() {
    let text = format!(
        "{}[[setting]]\nkey = \"a.b\"\nlabel = \"M\"\nkind = {{ type = \"bool\" }}\n",
        setting("a.b", "{ type = \"bool\" }")
    );
    let message = rejected(&text);
    assert!(
        message.contains("a.b") && message.contains("twice"),
        "{message}"
    );
}

#[test]
fn a_key_that_is_also_a_group_is_rejected() {
    let text = format!(
        "{}[[setting]]\nkey = \"volume.pin-a\"\nlabel = \"M\"\nkind = {{ type = \"bool\" }}\n",
        setting("volume", "{ type = \"bool\" }")
    );
    let message = rejected(&text);
    assert!(
        message.contains("volume") && message.contains("volume.pin-a"),
        "{message}"
    );
}

#[test]
fn a_sibling_with_a_common_prefix_is_not_a_collision() {
    let text = format!(
        "{}[[setting]]\nkey = \"volume-max\"\nlabel = \"M\"\nkind = {{ type = \"bool\" }}\n",
        setting("volume", "{ type = \"bool\" }")
    );
    assert!(parse(&text).is_ok());
}

#[test]
fn malformed_keys_are_rejected() {
    for key in [
        "",
        ".a",
        "a.",
        "a..b",
        "A",
        "a b",
        "a/b",
        "enabled",
        "enabled.x",
    ] {
        let message = rejected(&setting(key, "{ type = \"bool\" }"));
        assert!(message.contains("key"), "{key:?}: {message}");
    }
}

#[test]
fn an_unsupported_kind_is_rejected() {
    for kind in [
        "{ type = \"percent\" }",
        "{ type = \"ordered-subset\", options = [] }",
        "{ type = \"inherit-bool\" }",
        "{ type = \"list\" }",
        "{ type = 3 }",
        "{ min = 0 }",
        "\"bool\"",
    ] {
        let message = rejected(&setting("a", kind));
        assert!(
            message.contains("kind") && message.contains("\"a\""),
            "{kind}: {message}"
        );
    }
}

#[test]
fn a_number_needs_a_sane_range() {
    for kind in [
        "{ type = \"number\" }",
        "{ type = \"number\", min = 5, max = 5, step = 1 }",
        "{ type = \"number\", min = 9, max = 5, step = 1 }",
        "{ type = \"number\", min = 0, max = 5, step = 0 }",
        "{ type = \"number\", min = 0, max = 5, step = -1 }",
        "{ type = \"number\", min = \"0\", max = 5, step = 1 }",
    ] {
        assert!(parse(&setting("a", kind)).is_err(), "{kind}");
    }
    let manifest = parse(&setting(
        "a",
        "{ type = \"number\", min = 0.5, max = 5, unit = \"ms\" }",
    ))
    .unwrap();
    assert_eq!(
        manifest.settings[0].kind,
        SettingKind::Number {
            min: 0.5,
            max: 5.0,
            step: 1.0,
            unit: Some("ms".into())
        }
    );
}

#[test]
fn a_choice_needs_unique_options() {
    for kind in [
        "{ type = \"choice\" }",
        "{ type = \"choice\", options = [] }",
        "{ type = \"choice\", options = [{ label = \"A\" }] }",
        "{ type = \"choice\", options = [{ value = \"a\" }, { value = \"a\" }] }",
    ] {
        assert!(parse(&setting("a", kind)).is_err(), "{kind}");
    }
    let manifest = parse(&setting(
        "a",
        "{ type = \"choice\", options = [{ value = \"a\" }] }",
    ))
    .unwrap();
    let SettingKind::Choice { options } = &manifest.settings[0].kind else {
        panic!("choice expected");
    };
    assert_eq!(options[0].label, "a", "a missing label is the value");
}

#[test]
fn the_command_kind_expands_to_the_control_commands_and_none() {
    let manifest = parse(&setting("button", "{ type = \"command\" }")).unwrap();
    let SettingKind::Choice { options } = &manifest.settings[0].kind else {
        panic!("a command setting is a choice");
    };
    assert_eq!(options.first().map(|o| o.value.as_str()), Some(""));
    assert_eq!(options.first().map(|o| o.label.as_str()), Some("None"));
    let offered: BTreeSet<&str> = options.iter().skip(1).map(|o| o.value.as_str()).collect();
    assert_eq!(offered.len(), options.len() - 1, "no duplicates");
    let control: BTreeSet<&str> = Command::CONTROL_COMMANDS
        .iter()
        .map(|c| c.clone().as_str())
        .collect();
    assert_eq!(offered, control);
}

#[test]
fn every_offered_command_parses_and_is_a_control_command() {
    for option in command_options().iter().skip(1) {
        let command = Command::parse(&option.value)
            .unwrap_or_else(|| panic!("{} does not parse", option.value));
        assert!(command.is_control(), "{}", option.value);
        assert!(!option.label.is_empty());
        assert_ne!(option.label, option.value, "labels are readable");
    }
}

#[test]
fn no_settings_write_is_offered() {
    let values: Vec<String> = command_options().into_iter().map(|o| o.value).collect();
    for value in &values {
        assert!(!value.starts_with("setting"), "{value}");
        assert!(!value.starts_with("reset"), "{value}");
    }
}

// --- discovery -----------------------------------------------------

fn install(root: &Path, name: &str, manifest: &str, exec: Option<&str>) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.toml"), manifest).unwrap();
    if let Some(exec) = exec {
        let path = dir.join(exec);
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn manifest_for(name: &str) -> String {
    format!("name = \"{name}\"\nversion = \"1.0.0\"\nexec = \"run\"\nprotocol = 1\n")
}

#[test]
fn discovery_returns_the_plugins_sorted_by_name() {
    let root = tempfile::tempdir().unwrap();
    for name in ["zeta", "alpha", "mid"] {
        install(root.path(), name, &manifest_for(name), Some("run"));
    }
    let plugins = discover(root.path());
    let names: Vec<&str> = plugins.iter().map(|p| p.manifest.name.as_str()).collect();
    assert_eq!(names, ["alpha", "mid", "zeta"]);
    let canonical = root.path().canonicalize().unwrap();
    assert_eq!(plugins[0].dir, canonical.join("alpha"));
    assert_eq!(plugins[0].exec_path(), canonical.join("alpha/run"));
}

// --- symlinks must not leave the plugin root ---------------------------

#[test]
fn an_exec_symlinked_outside_the_root_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    install(
        outside.path(),
        "elsewhere",
        &manifest_for("elsewhere"),
        Some("evil"),
    );
    install(root.path(), "p", &manifest_for("p"), None);
    std::os::unix::fs::symlink(
        outside.path().join("elsewhere/evil"),
        root.path().join("p/run"),
    )
    .unwrap();
    let message = Plugin::load(&root.path().join("p"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("outside"), "{message}");
    assert!(discover(root.path()).is_empty());
}

#[test]
fn a_plugin_dir_symlinked_from_outside_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    install(outside.path(), "p", &manifest_for("p"), Some("run"));
    std::os::unix::fs::symlink(outside.path().join("p"), root.path().join("p")).unwrap();
    let message = Plugin::load(&root.path().join("p"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("outside"), "{message}");
    assert!(discover(root.path()).is_empty());
}

#[test]
fn an_exec_symlink_that_stays_inside_the_plugin_dir_is_fine() {
    let root = tempfile::tempdir().unwrap();
    install(root.path(), "p", &manifest_for("p"), None);
    install(root.path(), "p/bin", "", Some("real"));
    std::fs::remove_file(root.path().join("p/bin/plugin.toml")).unwrap();
    std::os::unix::fs::symlink("bin/real", root.path().join("p/run")).unwrap();
    let plugins = discover(root.path());
    assert_eq!(plugins.len(), 1);
}

#[test]
fn a_symlinked_root_is_followed() {
    let real = tempfile::tempdir().unwrap();
    let links = tempfile::tempdir().unwrap();
    install(real.path(), "p", &manifest_for("p"), Some("run"));
    let link = links.path().join("plugins");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    let plugins = discover(&link);
    assert_eq!(plugins.len(), 1);
    assert_eq!(
        plugins[0].dir,
        real.path().canonicalize().unwrap().join("p")
    );
}

#[test]
fn discovery_of_a_missing_dir_is_empty() {
    let root = tempfile::tempdir().unwrap();
    assert!(discover(&root.path().join("nope")).is_empty());
}

#[test]
fn discovery_skips_what_is_not_a_valid_plugin() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    install(root.path(), "good", &manifest_for("good"), Some("run"));
    // a manifest naming another plugin
    install(root.path(), "liar", &manifest_for("good"), Some("run"));
    // a broken manifest
    install(root.path(), "broken", "name = ", Some("run"));
    // the exec is missing
    install(root.path(), "hollow", &manifest_for("hollow"), None);
    // the exec is not executable
    install(root.path(), "inert", &manifest_for("inert"), Some("run"));
    std::fs::set_permissions(
        root.path().join("inert/run"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    // a dir without a manifest, a hidden dir, a stray file
    std::fs::create_dir(root.path().join("empty")).unwrap();
    install(
        root.path(),
        ".hidden",
        &manifest_for(".hidden"),
        Some("run"),
    );
    std::fs::write(root.path().join("README"), "x").unwrap();

    let names: Vec<String> = discover(root.path())
        .into_iter()
        .map(|p| p.manifest.name)
        .collect();
    assert_eq!(names, ["good"]);
}

#[test]
fn loading_names_the_reason_a_plugin_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    install(root.path(), "hollow", &manifest_for("hollow"), None);
    let message = Plugin::load(&root.path().join("hollow"))
        .unwrap_err()
        .to_string();
    assert!(
        message.contains("exec") && message.contains("run"),
        "{message}"
    );
    std::fs::create_dir(root.path().join("empty")).unwrap();
    let message = Plugin::load(&root.path().join("empty"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("plugin.toml"), "{message}");
}

#[test]
fn the_plugin_dir_default_is_the_images() {
    assert_eq!(
        PLUGIN_DIR,
        option_env!("MESTRO_PLUGIN_DIR").unwrap_or("/usr/lib/mestro/plugins")
    );
}

#[test]
fn build_rs_reruns_on_every_variable_read_here() {
    let build_rs = include_str!("../../build.rs");
    let source = include_str!("mod.rs");
    let vars: Vec<&str> = source
        .split("option_env!(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|var| var.starts_with("MESTRO_"))
        .collect();
    assert!(!vars.is_empty());
    for var in vars {
        assert!(
            build_rs.contains(&format!("\"{var}\"")),
            "build.rs must emit rerun-if-env-changed for {var}"
        );
    }
}

// --- the log cannot be filled from a manifest --------------------------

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

/// capture this thread's log until the guard drops
fn capture_log() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let guard = tracing::subscriber::set_default(Capture(captured.clone()));
    (captured, guard)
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
}

#[test]
fn an_over_large_manifest_is_rejected_without_its_content() {
    let root = tempfile::tempdir().unwrap();
    install(root.path(), "big", &manifest_for("big"), Some("run"));
    let path = root.path().join("big/plugin.toml");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&"x".repeat(1024 * 1024));
    std::fs::write(&path, &text).unwrap();
    let message = Plugin::load(&root.path().join("big"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("64 KiB"), "{message}");
    assert!(message.len() < 200, "{message}");
    assert!(!message.contains("xxxx"), "the content reaches the error");
}

#[test]
fn a_huge_name_or_kind_yields_a_short_error() {
    let text = format!(
        "name = \"{}\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n",
        "a".repeat(50_000)
    );
    let message = Manifest::parse(&text, "amp").unwrap_err().to_string();
    assert!(message.len() < 300, "{} bytes: {message}", message.len());
    assert!(message.contains("is not the directory name"), "{message}");

    let kind = format!("{{ type = \"{}\" }}", "x".repeat(50_000));
    let text = format!(
        "name = \"amp\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n[[setting]]\nkey = \"a\"\nlabel = \"L\"\nkind = {kind}\n"
    );
    let message = Manifest::parse(&text, "amp").unwrap_err().to_string();
    assert!(message.len() < 300, "{} bytes: {message}", message.len());
    assert!(message.contains("is not supported"), "{message}");
}

#[test]
fn a_huge_invalid_manifest_yields_a_short_error() {
    let text = format!("name = \"{}\"", "a".repeat(50_000));
    let message = Manifest::parse(&text, "amp").unwrap_err().to_string();
    assert!(message.len() < 300, "{} bytes: {message}", message.len());
}

#[test]
fn many_unknown_keys_yield_one_capped_line() {
    let (log, _guard) = capture_log();
    let mut text = String::from("name = \"amp\"\nversion = \"1\"\nexec = \"run\"\nprotocol = 1\n");
    text.push_str(&format!("{} = 1\n", "k".repeat(50_000)));
    for n in 0..10_000 {
        text.push_str(&format!("k{n} = 1\n"));
    }
    Manifest::parse(&text, "amp").unwrap();
    // the same manifest again: nothing is re-logged
    Manifest::parse(&text, "amp").unwrap();
    let lines = log.containing("unknown manifest keys");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].len() < 300,
        "{} bytes: {}",
        lines[0].len(),
        lines[0]
    );
    assert!(lines[0].contains("+9993 more"), "{}", lines[0]);
}

#[test]
fn a_broken_dir_is_logged_once_per_distinct_error() {
    let (log, _guard) = capture_log();
    let root = tempfile::tempdir().unwrap();
    install(root.path(), "hollow", &manifest_for("hollow"), None);
    for _ in 0..25 {
        discover(root.path());
    }
    assert_eq!(
        log.containing("skipped").len(),
        1,
        "once, not per discovery"
    );
    // a different problem in the same dir is a new line…
    std::fs::write(root.path().join("hollow/plugin.toml"), "name = ").unwrap();
    for _ in 0..25 {
        discover(root.path());
    }
    assert_eq!(log.containing("skipped").len(), 2);
    // …and nothing is re-logged after that
    for _ in 0..25 {
        discover(root.path());
    }
    assert_eq!(log.containing("skipped").len(), 2);
}

#[test]
fn a_missing_plugin_dir_is_logged_once() {
    let (log, _guard) = capture_log();
    let root = tempfile::tempdir().unwrap();
    for _ in 0..25 {
        assert!(discover(&root.path().join("nope")).is_empty());
    }
    assert_eq!(log.containing("no plugins").len(), 1);
}
