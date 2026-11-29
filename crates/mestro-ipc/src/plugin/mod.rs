//! The plugin wire protocol: line-delimited JSON over the plugin
//! process's stdin/stdout, one object per line, tagged by `"type"`
//! (kebab-case). The host sends [`HostMessage`]s, the plugin
//! answers with [`PluginMessage`]s; a plugin's `command` carries
//! the same vocabulary as the ctl socket ([`crate::command`]).
//! Pinned by `tests/plugin-golden.json`; a change there is a
//! protocol change (bump [`PROTOCOL`], update `docs/plugins.md`).
//!
//! A type this side does not know is not an error: parsing names
//! it ([`LineError::UnknownType`]) and the caller logs it once and
//! moves on, so newer plugins and hosts keep working together.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// the protocol version both sides name in `hello` and `ready`
pub const PROTOCOL: u32 = 1;

/// the plugin's `[plugins.<name>]` values (the JSON form of a TOML
/// table): what a `config` message carries
pub type ConfigValues = serde_json::Map<String, serde_json::Value>;

/// host → plugin
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum HostMessage {
    /// the first line after spawn
    Hello { protocol: u32, mestro: String },
    /// the plugin's settings, after `hello` and on every change
    Config { values: ConfigValues },
    /// the player, after `config` and then on change
    State(StateFrame),
    /// the plugin should exit within 2 s
    Shutdown,
}

/// plugin → host
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PluginMessage {
    /// the answer to `hello`
    Ready { protocol: u32 },
    /// one control command in the ctl vocabulary
    Command { cmd: String },
    /// a line for mestro's log
    Log { level: LogLevel, msg: String },
}

/// what a plugin may observe of the player
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StateFrame {
    pub powered: bool,
    pub playing: bool,
    /// 0..100, owned by Music Assistant
    pub volume: i32,
    pub standby: bool,
    pub has_media: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// the external source's name (AirPlay, …); null on the queue
    pub source: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

/// why a line did not parse into a message; the texts inside are
/// capped (a few hundred bytes), never the peer's whole line
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineError {
    /// not JSON at all
    InvalidJson(String),
    /// JSON, but not an object with a string `type`, or a known
    /// type with wrong fields
    Malformed(String),
    /// a well-formed object whose `type` this side does not know
    UnknownType(String),
}

impl std::fmt::Display for LineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(why) => write!(f, "invalid JSON: {why}"),
            Self::Malformed(why) => write!(f, "malformed message: {why}"),
            Self::UnknownType(kind) => write!(f, "unknown message type {kind:?}"),
        }
    }
}

impl std::error::Error for LineError {}

impl HostMessage {
    /// every `type` this direction speaks
    pub const TYPES: &'static [&'static str] = &["hello", "config", "state", "shutdown"];

    pub fn parse_line(line: &str) -> Result<Self, LineError> {
        parse_tagged(line, Self::TYPES)
    }
}

impl PluginMessage {
    /// every `type` this direction speaks
    pub const TYPES: &'static [&'static str] = &["ready", "command", "log"];

    pub fn parse_line(line: &str) -> Result<Self, LineError> {
        parse_tagged(line, Self::TYPES)
    }
}

/// the wire form of one message: compact JSON plus the line's
/// `\n` (string newlines are escaped, so it is the only one)
pub fn encode_line<T: Serialize>(message: &T) -> Result<String, serde_json::Error> {
    let mut line = serde_json::to_string(message)?;
    line.push('\n');
    Ok(line)
}

/// how much of a parser's text or of a peer's type name an error keeps
const MAX_ERROR_BYTES: usize = 200;

/// `text` cut at a character boundary: serde's messages quote the
/// offending input, which a peer controls
fn capped(text: &str) -> String {
    if text.len() <= MAX_ERROR_BYTES {
        return text.to_string();
    }
    let mut end = MAX_ERROR_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text.get(..end).unwrap_or_default())
}

fn parse_tagged<T: DeserializeOwned>(line: &str, known: &[&str]) -> Result<T, LineError> {
    let value: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|e| LineError::InvalidJson(capped(&e.to_string())))?;
    let kind = value
        .as_object()
        .and_then(|object| object.get("type"))
        .and_then(|kind| kind.as_str())
        .ok_or_else(|| LineError::Malformed("no string \"type\" field".into()))?;
    if !known.contains(&kind) {
        return Err(LineError::UnknownType(capped(kind)));
    }
    serde_json::from_value(value).map_err(|e| LineError::Malformed(capped(&e.to_string())))
}

#[cfg(test)]
mod tests;
