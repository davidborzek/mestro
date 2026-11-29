//! The plugin wire shapes pinned as JSON: every message, both
//! directions. A deliberate protocol change regenerates the file
//! (`UPDATE_GOLDEN=1 cargo test -p mestro-ipc plugin`, then rerun
//! without it); an accidental one fails here.

use mestro_ipc::plugin::{HostMessage, LogLevel, PluginMessage, StateFrame, PROTOCOL};
use serde_json::{json, Value};

const GOLDEN: &str = include_str!("plugin-golden.json");

fn config_values() -> serde_json::Map<String, Value> {
    let Value::Object(values) = json!({
        "volume": { "pin-a": 17, "pin-b": 27 },
        "invert": false,
        "label": "amp",
    }) else {
        unreachable!("a json! object literal")
    };
    values
}

fn host_messages() -> Vec<HostMessage> {
    vec![
        HostMessage::Hello {
            protocol: PROTOCOL,
            mestro: "0.1.0".into(),
        },
        HostMessage::Config {
            values: config_values(),
        },
        HostMessage::Config {
            values: serde_json::Map::new(),
        },
        HostMessage::State(StateFrame {
            powered: true,
            playing: false,
            volume: 42,
            standby: false,
            has_media: true,
            title: "Blue in Green".into(),
            artist: "Miles Davis".into(),
            album: "Kind of Blue".into(),
            source: None,
        }),
        HostMessage::State(StateFrame {
            powered: true,
            playing: true,
            volume: 0,
            standby: false,
            has_media: true,
            title: "AirPlay".into(),
            artist: String::new(),
            album: String::new(),
            source: Some("AirPlay Receiver".into()),
        }),
        HostMessage::Shutdown,
    ]
}

fn plugin_messages() -> Vec<PluginMessage> {
    vec![
        PluginMessage::Ready { protocol: PROTOCOL },
        PluginMessage::Command {
            cmd: "next-track".into(),
        },
        PluginMessage::Log {
            level: LogLevel::Info,
            msg: "started".into(),
        },
        PluginMessage::Log {
            level: LogLevel::Warn,
            msg: "pin 17 is busy".into(),
        },
        PluginMessage::Log {
            level: LogLevel::Error,
            msg: "no gpiochip".into(),
        },
    ]
}

fn snapshot() -> Value {
    json!({
        "host": host_messages(),
        "plugin": plugin_messages(),
    })
}

#[test]
fn plugin_wire_shapes_match_the_golden_json() {
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plugin-golden.json");
        let pretty = serde_json::to_string_pretty(&snapshot()).expect("serialize snapshot");
        std::fs::write(&path, pretty + "\n").expect("write golden");
        panic!("golden updated — rerun without UPDATE_GOLDEN");
    }
    let golden: Value = serde_json::from_str(GOLDEN).expect("golden parses");
    assert_eq!(
        snapshot(),
        golden,
        "the plugin protocol drifted from the golden JSON (UPDATE_GOLDEN=1 regenerates it)"
    );
}

#[test]
fn plugin_golden_host_lines_parse_back() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("golden parses");
    let frames = golden["host"].as_array().expect("host array");
    assert_eq!(frames.len(), host_messages().len());
    for (frame, expected) in frames.iter().zip(host_messages()) {
        let parsed = HostMessage::parse_line(&frame.to_string()).expect("line parses");
        assert_eq!(parsed, expected, "{frame}");
    }
}

#[test]
fn plugin_golden_plugin_lines_parse_back() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("golden parses");
    let frames = golden["plugin"].as_array().expect("plugin array");
    assert_eq!(frames.len(), plugin_messages().len());
    for (frame, expected) in frames.iter().zip(plugin_messages()) {
        let parsed = PluginMessage::parse_line(&frame.to_string()).expect("line parses");
        assert_eq!(parsed, expected, "{frame}");
    }
}

#[test]
fn plugin_golden_covers_every_message_type() {
    let golden: Value = serde_json::from_str(GOLDEN).expect("golden parses");
    for (side, known) in [
        ("host", HostMessage::TYPES),
        ("plugin", PluginMessage::TYPES),
    ] {
        let seen: std::collections::BTreeSet<&str> = golden[side]
            .as_array()
            .expect("array")
            .iter()
            .filter_map(|frame| frame["type"].as_str())
            .collect();
        let known: std::collections::BTreeSet<&str> = known.iter().copied().collect();
        assert_eq!(seen, known, "{side} messages the golden does not pin");
    }
}
