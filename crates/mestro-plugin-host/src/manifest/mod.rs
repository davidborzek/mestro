//! Plugin manifests (`plugin.toml`) and discovery under the plugin
//! dir. A manifest names the executable, the protocol version and
//! the plugin's settings; the settings come out as plain data
//! ([`Setting`], [`SettingKind`]) that the binary maps into its
//! settings schema — this crate does not know that schema.
//!
//! The kinds mirror the schema's bool/choice/number/text, plus one
//! plugin-only kind, `command`: it expands here into a choice of
//! every control command and an empty "none".
//!
//! A manifest is a file someone else wrote: the read is capped and
//! every diagnostic (the error texts, the log lines) is short, so no
//! manifest can fill mestro's log.

use mestro_ipc::command::Command;
use mestro_ipc::plugin::PROTOCOL;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

/// where the image keeps plugins (`<dir>/<name>/plugin.toml`);
/// a build setting, CONTRIBUTING.md "Building for another image"
pub const PLUGIN_DIR: &str =
    mestro_os::paths::setting(option_env!("MESTRO_PLUGIN_DIR"), "/usr/lib/mestro/plugins");

const MANIFEST_FILE: &str = "plugin.toml";

/// the top-level keys this version reads; others are ignored so a
/// newer manifest keeps working
const KNOWN_KEYS: &[&str] = &[
    "name",
    "version",
    "description",
    "exec",
    "protocol",
    "devices",
    "setting",
];

/// the plugin's `enabled` flag lives beside its settings in
/// `[plugins.<name>]`, so no setting may take the word
const RESERVED_KEY: &str = "enabled";

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// the directory name and the `[plugins.<name>]` table
    pub name: String,
    pub version: String,
    pub description: String,
    /// relative to the plugin dir
    pub exec: String,
    pub protocol: u32,
    /// documented, not enforced
    pub devices: Vec<String>,
    pub settings: Vec<Setting>,
}

/// one settings field; `key` is relative to `plugins.<name>`
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    pub kind: SettingKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingKind {
    Bool,
    /// also what a `command` setting becomes
    Choice {
        options: Vec<ChoiceOption>,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        unit: Option<String>,
    },
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError(String);

/// how much of a diagnostic is shown: the strings inside (names,
/// kinds, serde's and toml's messages) are the manifest author's
const MAX_DIAGNOSTIC_BYTES: usize = 200;

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&short(&self.0, MAX_DIAGNOSTIC_BYTES))
    }
}

/// `text` cut to `max` bytes at a character boundary
fn short(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text.get(..end).unwrap_or_default())
}

/// which diagnostics were already logged for one key (a plugin dir or
/// the root): a repeatable discovery diagnostic is logged the first
/// time its text is seen for that key, so repeated discovery cannot
/// re-log the same broken manifest forever. The keys are path
/// segments and the texts are capped, so the registry stays small.
/// Returns whether the diagnostic is new.
/// how many distinct diagnostics one key (a plugin dir or the root)
/// is ever logged for
const MAX_DIAGNOSTICS_PER_KEY: usize = 8;
/// how many keys the registry ever tracks
const MAX_TRACKED_KEYS: usize = 256;

/// what the caller does with a diagnostic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Note {
    /// first time for this key: log it
    Log,
    /// seen before, or everything for this key is over: log nothing
    Mute,
    /// the key's budget is used up: log the one suppression line —
    /// nothing after
    Suppress,
    /// more keys than the registry tracks: the one global
    /// suppression line — no new key is logged after it
    Capped,
}

/// the diagnostics already logged for one key
struct KeyDiagnostics {
    texts: BTreeSet<String>,
    /// the suppression line for this key was logged
    suppressed: bool,
}

/// the process-wide discovery registry
struct Registry {
    keys: BTreeMap<String, KeyDiagnostics>,
    /// the global suppression line was logged
    capped: bool,
}

fn registry() -> &'static Mutex<Registry> {
    static REPORTED: OnceLock<Mutex<Registry>> = OnceLock::new();
    REPORTED.get_or_init(|| {
        Mutex::new(Registry {
            keys: BTreeMap::new(),
            capped: false,
        })
    })
}

/// which diagnostics were already logged for which keys (a plugin
/// dir or the plugin root): a diagnostic is logged the first time its
/// text is seen for that key, so repeated discovery cannot re-log
/// the same broken manifest forever. Both the registry and the log
/// are bounded — per key and in the number of keys; past either,
/// one suppression line and then silence. Nothing is ever evicted,
/// which would allow re-logging.
fn note_diagnostic(key: &str, text: &str) -> Note {
    // plain inserts: a poisoned registry is still consistent
    let mut registry = registry().lock().unwrap_or_else(PoisonError::into_inner);
    // a new key beyond the cap: announced once, then silence — the
    // tracked keys keep working
    if registry.keys.len() >= MAX_TRACKED_KEYS && !registry.keys.contains_key(key) {
        if registry.capped {
            return Note::Mute;
        }
        registry.capped = true;
        return Note::Capped;
    }
    if let Some(key_reported) = registry.keys.get_mut(key) {
        if key_reported.suppressed || key_reported.texts.contains(text) {
            return Note::Mute;
        }
        if key_reported.texts.len() >= MAX_DIAGNOSTICS_PER_KEY {
            key_reported.suppressed = true;
            return Note::Suppress;
        }
        key_reported.texts.insert(text.to_string());
        return Note::Log;
    }
    registry.keys.insert(
        key.to_string(),
        KeyDiagnostics {
            texts: BTreeSet::from([text.to_string()]),
            suppressed: false,
        },
    );
    Note::Log
}

/// the line to log for a diagnostic, if any: the text itself the
/// first time per key (`shown` is the clipped prefix), a per-key or
/// global suppression line past the bounds, nothing after
fn diagnostic_line(key: &str, shown: &str, text: &str) -> Option<String> {
    match note_diagnostic(key, text) {
        Note::Log => Some(format!("{shown}: {text}")),
        Note::Suppress => Some(format!("{shown}: further manifest problems suppressed")),
        Note::Capped => Some(format!(
            "more broken plugin dirs than {MAX_TRACKED_KEYS}: further ones suppressed"
        )),
        Note::Mute => None,
    }
}

/// how many keys and distinct diagnostics the discovery registry
/// holds — its bounds, for tests. Hidden: not part of the public
/// surface.
#[doc(hidden)]
pub fn diagnostic_registry_size() -> (usize, usize) {
    // plain reads: a poisoned registry is still consistent
    let registry = registry().lock().unwrap_or_else(PoisonError::into_inner);
    (
        registry.keys.len(),
        registry.keys.values().map(|key| key.texts.len()).sum(),
    )
}

/// how many unknown manifest keys one log line names
const MAX_LISTED_KEYS: usize = 8;

/// one line naming at most the first keys (each clipped), plus how
/// many more there are
fn unknown_keys_line(keys: &[&String]) -> String {
    let mut listed: Vec<String> = keys
        .iter()
        .take(MAX_LISTED_KEYS)
        .map(|key| short(key, 32))
        .collect();
    if keys.len() > MAX_LISTED_KEYS {
        listed.push(format!("+{} more", keys.len() - MAX_LISTED_KEYS));
    }
    listed.join(", ")
}

impl std::error::Error for ManifestError {}

fn error<T>(message: impl Into<String>) -> Result<T, ManifestError> {
    Err(ManifestError(message.into()))
}

/// the manifest as written: every field optional so a missing one
/// is reported by name, kinds still raw
#[derive(Deserialize)]
struct RawManifest {
    name: Option<String>,
    version: Option<String>,
    #[serde(default)]
    description: String,
    exec: Option<String>,
    protocol: Option<u32>,
    #[serde(default)]
    devices: Vec<String>,
    #[serde(default)]
    setting: Vec<RawSetting>,
}

#[derive(Deserialize)]
struct RawSetting {
    key: Option<String>,
    label: Option<String>,
    help: Option<String>,
    kind: Option<toml::Value>,
}

impl Manifest {
    /// parse and validate `text`; `dir_name` is the plugin's
    /// directory, which the manifest's `name` must equal
    pub fn parse(text: &str, dir_name: &str) -> Result<Self, ManifestError> {
        let table: toml::Table = text
            .parse()
            .map_err(|e| ManifestError(format!("invalid {MANIFEST_FILE}: {e}")))?;
        let unknown: Vec<&String> = table
            .keys()
            .filter(|key| !KNOWN_KEYS.contains(&key.as_str()))
            .collect();
        if !unknown.is_empty() {
            let listing = unknown_keys_line(&unknown);
            let shown = format!("plugin {}", short(dir_name, 64));
            if let Some(line) = diagnostic_line(
                dir_name,
                &shown,
                &format!("ignoring unknown manifest keys: {listing}"),
            ) {
                tracing::debug!("{line}");
            }
        }
        let raw: RawManifest = table
            .try_into()
            .map_err(|e| ManifestError(format!("invalid {MANIFEST_FILE}: {e}")))?;

        let name = required(raw.name, "name")?;
        if !is_plain_word(&name) {
            return error(format!(
                "name {:?} must be lowercase letters, digits, '-' and '_'",
                short(&name, 60)
            ));
        }
        if name != dir_name {
            return error(format!(
                "name {:?} is not the directory name {dir_name:?}",
                short(&name, 60)
            ));
        }
        let version = required(raw.version, "version")?;
        let exec = required(raw.exec, "exec")?;
        if !stays_inside(&exec) {
            return error(format!(
                "exec {:?} must be a relative path inside the plugin directory",
                short(&exec, 60)
            ));
        }
        let Some(protocol) = raw.protocol else {
            return error("missing protocol");
        };
        if protocol != PROTOCOL {
            return error(format!(
                "protocol {protocol} is not supported (this mestro speaks {PROTOCOL})"
            ));
        }
        let settings = raw
            .setting
            .into_iter()
            .map(Setting::from_raw)
            .collect::<Result<Vec<_>, _>>()?;
        reject_colliding_keys(&settings)?;
        Ok(Self {
            name,
            version,
            description: raw.description,
            exec,
            protocol,
            devices: raw.devices,
            settings,
        })
    }
}

fn required(value: Option<String>, field: &str) -> Result<String, ManifestError> {
    match value {
        Some(value) if !value.trim().is_empty() => Ok(value),
        _ => error(format!("missing {field}")),
    }
}

/// lowercase ASCII words: plugin names and key segments
fn is_plain_word(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn stays_inside(exec: &str) -> bool {
    !exec.is_empty()
        && Path::new(exec)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

impl Setting {
    fn from_raw(raw: RawSetting) -> Result<Self, ManifestError> {
        let Some(key) = raw.key else {
            return error("a setting has no key");
        };
        if !key.split('.').all(is_plain_word) {
            return error(format!(
                "setting key {:?} must be dotted lowercase words (letters, digits, '-', '_')",
                short(&key, 60)
            ));
        }
        if key.split('.').next() == Some(RESERVED_KEY) {
            return error(format!(
                "setting key {:?} uses the reserved word {RESERVED_KEY:?}",
                short(&key, 60)
            ));
        }
        let Some(label) = raw.label.filter(|label| !label.trim().is_empty()) else {
            return error(format!("setting {:?} has no label", short(&key, 60)));
        };
        let Some(kind) = raw.kind else {
            return error(format!("setting {:?}: missing kind", short(&key, 60)));
        };
        let kind = SettingKind::from_value(&key, &kind)?;
        Ok(Self {
            key,
            label,
            help: raw.help,
            kind,
        })
    }
}

impl SettingKind {
    fn from_value(key: &str, value: &toml::Value) -> Result<Self, ManifestError> {
        let kind_error = |message: &str| -> Result<Self, ManifestError> {
            error(format!("setting {:?}: kind {message}", short(key, 60)))
        };
        let Some(table) = value.as_table() else {
            return kind_error("must be a table with a type");
        };
        let Some(type_name) = table.get("type") else {
            return kind_error("has no type");
        };
        let Some(type_name) = type_name.as_str() else {
            return kind_error("type must be a string");
        };
        match type_name {
            "bool" => Ok(Self::Bool),
            "text" => Ok(Self::Text),
            "command" => Ok(Self::Choice {
                options: command_options(),
            }),
            "choice" => {
                let Some(entries) = table.get("options").and_then(toml::Value::as_array) else {
                    return kind_error("choice needs an options array");
                };
                let mut options: Vec<ChoiceOption> = Vec::new();
                for entry in entries {
                    let Some(option_value) = entry.get("value").and_then(toml::Value::as_str)
                    else {
                        return kind_error("choice options need a string value");
                    };
                    if options.iter().any(|option| option.value == option_value) {
                        return kind_error(&format!("choice lists {option_value:?} twice"));
                    }
                    let label = entry
                        .get("label")
                        .and_then(toml::Value::as_str)
                        .unwrap_or(option_value);
                    options.push(ChoiceOption {
                        value: option_value.to_string(),
                        label: label.to_string(),
                    });
                }
                if options.is_empty() {
                    return kind_error("choice needs at least one option");
                }
                Ok(Self::Choice { options })
            }
            "number" => {
                let number = |field: &str| match table.get(field) {
                    Some(toml::Value::Integer(i)) => Some(*i as f64),
                    Some(toml::Value::Float(f)) if f.is_finite() => Some(*f),
                    _ => None,
                };
                let (Some(min), Some(max)) = (number("min"), number("max")) else {
                    return kind_error("number needs numeric min and max");
                };
                let step = match table.get("step") {
                    None => 1.0,
                    Some(_) => match number("step") {
                        Some(step) => step,
                        None => return kind_error("number step must be numeric"),
                    },
                };
                if max <= min {
                    return kind_error("number max must be above min");
                }
                if step <= 0.0 {
                    return kind_error("number step must be positive");
                }
                let unit = table
                    .get("unit")
                    .and_then(toml::Value::as_str)
                    .map(str::to_string);
                Ok(Self::Number {
                    min,
                    max,
                    step,
                    unit,
                })
            }
            other => {
                let kind = other.to_string();
                kind_error(&format!(
                    "type {:?} is not supported (bool, choice, number, text or command)",
                    short(&kind, 60)
                ))
            }
        }
    }
}

/// one key must not be both a value and a group of values
/// (`volume` beside `volume.pin-a`), nor declared twice
fn reject_colliding_keys(settings: &[Setting]) -> Result<(), ManifestError> {
    for (index, setting) in settings.iter().enumerate() {
        let key = setting.key.as_str();
        for other in settings.iter().skip(index + 1) {
            let other = other.key.as_str();
            if key == other {
                return error(format!(
                    "setting key {:?} is declared twice",
                    short(key, 60)
                ));
            }
            for (leaf, group) in [(key, other), (other, key)] {
                if group
                    .strip_prefix(leaf)
                    .is_some_and(|rest| rest.starts_with('.'))
                {
                    return error(format!(
                        "setting key {:?} is also a group: {:?} is nested under it",
                        short(leaf, 60),
                        short(group, 60)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// what a `command` setting offers: nothing, then every control
/// command with a fixed wire form
fn command_options() -> Vec<ChoiceOption> {
    let none = ChoiceOption {
        value: String::new(),
        label: "None".into(),
    };
    std::iter::once(none)
        .chain(
            Command::CONTROL_COMMANDS
                .iter()
                .map(|command| ChoiceOption {
                    value: command.clone().as_str().to_string(),
                    label: command_label(command).to_string(),
                }),
        )
        .collect()
}

fn command_label(command: &Command) -> &'static str {
    match command {
        Command::PlayPause => "Play / pause",
        Command::NextTrack => "Next track",
        Command::PrevTrack => "Previous track",
        Command::VolumeUp => "Volume up",
        Command::VolumeDown => "Volume down",
        Command::StandbyToggle => "Toggle standby",
        Command::StandbyOn => "Go to standby",
        Command::StandbyOff => "Wake up",
        Command::NowPlaying => "Open now playing",
        Command::Queue => "Open queue",
        Command::Vu => "Open VU meters",
        Command::CycleForward => "Next view",
        Command::CycleBack => "Previous view",
        Command::Back => "Back",
        Command::Home => "Home",
        // not offered (CONTROL_COMMANDS lists none of them)
        Command::VuSelect(_)
        | Command::SetSetting { .. }
        | Command::ResetSetting { .. }
        | Command::ResetAllSettings => "",
    }
}

/// a discovered plugin: where it lives and what it declares
#[derive(Debug, Clone, PartialEq)]
pub struct Plugin {
    pub dir: PathBuf,
    pub manifest: Manifest,
}

impl Plugin {
    /// read and validate `<dir>/plugin.toml`; the executable must
    /// exist and be executable. Symlinks are resolved first and must
    /// stay inside: the plugin directory inside its parent (the plugin
    /// root), the manifest and the executable inside the plugin
    /// directory. `dir` of the result is the resolved path.
    pub fn load(dir: &Path) -> Result<Self, ManifestError> {
        let dir_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let root = match dir.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => resolve(parent)?,
            _ => resolve(Path::new("."))?,
        };
        let dir = resolve(dir)?;
        if dir == root || !dir.starts_with(&root) {
            return error(format!(
                "plugin directory {} resolves outside the plugin root {}",
                dir.display(),
                root.display()
            ));
        }
        let path = resolve_inside(&dir, &dir.join(MANIFEST_FILE))?;
        let text = read_manifest(&path)?;
        let manifest = Manifest::parse(&text, dir_name)?;
        let exec_path = dir.join(&manifest.exec);
        if !exec_path.exists() {
            return error(format!(
                "exec {} is missing or not executable",
                exec_path.display()
            ));
        }
        let exec = resolve_inside(&dir, &exec_path)?;
        if !is_executable_file(&exec) {
            return error(format!(
                "exec {} is missing or not executable",
                exec.display()
            ));
        }
        Ok(Self { dir, manifest })
    }

    /// the executable (its directory is already resolved).
    /// Known gap: the symlink check in `load` and the spawn are two
    /// steps, so the files could change in between. Accepted: plugins
    /// live on a read-only squashfs and run as root anyway.
    pub fn exec_path(&self) -> PathBuf {
        self.dir.join(&self.manifest.exec)
    }
}

/// the path with every symlink resolved
fn resolve(path: &Path) -> Result<PathBuf, ManifestError> {
    path.canonicalize()
        .map_err(|e| ManifestError(format!("cannot resolve {}: {e}", path.display())))
}

/// `path` resolved, which must end up inside the resolved `dir`
fn resolve_inside(dir: &Path, path: &Path) -> Result<PathBuf, ManifestError> {
    let resolved = resolve(path)?;
    if !resolved.starts_with(dir) {
        return error(format!(
            "{} resolves outside the plugin directory ({})",
            path.display(),
            resolved.display()
        ));
    }
    Ok(resolved)
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// the largest manifest read; a plugin.toml is a few hundred bytes
const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// the manifest text, capped: a larger file is refused before its
/// content is ever parsed or logged
fn read_manifest(path: &Path) -> Result<String, ManifestError> {
    let file = std::fs::File::open(path)
        .map_err(|e| ManifestError(format!("cannot read {}: {e}", path.display())))?;
    let mut text = String::new();
    // one byte more than the limit tells "too big" from "fits"
    file.take(MAX_MANIFEST_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| ManifestError(format!("cannot read {}: {e}", path.display())))?;
    if text.len() > MAX_MANIFEST_BYTES {
        return error(format!(
            "{MANIFEST_FILE} is larger than {} KiB",
            MAX_MANIFEST_BYTES / 1024
        ));
    }
    Ok(text)
}

/// every valid plugin under `root`, sorted by name; a broken one
/// is logged and left out, a missing `root` is no plugins
pub fn discover(root: &Path) -> Vec<Plugin> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) => {
            let root_shown = root.display().to_string();
            let shown = format!("no plugins in {}", short(&root_shown, 128));
            if let Some(line) = diagnostic_line(&root_shown, &shown, &e.to_string()) {
                tracing::debug!("{line}");
            }
            return Vec::new();
        }
    };
    let mut plugins: Vec<Plugin> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && !path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with('.'))
        })
        .filter_map(|dir| match Plugin::load(&dir) {
            Ok(plugin) => Some(plugin),
            Err(e) => {
                let dir_shown = dir.display().to_string();
                let shown = format!("plugin {}", short(&dir_shown, 128));
                if let Some(line) = diagnostic_line(&dir_shown, &shown, &format!("skipped: {e}")) {
                    tracing::warn!("{line}");
                }
                None
            }
        })
        .collect();
    plugins.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    plugins
}

#[cfg(test)]
mod tests;
