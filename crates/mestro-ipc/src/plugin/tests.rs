use super::*;

#[test]
fn a_line_ends_with_one_newline_and_has_no_other() {
    let line = encode_line(&HostMessage::Shutdown).expect("encodes");
    assert_eq!(line, "{\"type\":\"shutdown\"}\n");
    let line = encode_line(&PluginMessage::Log {
        level: LogLevel::Info,
        msg: "two\nlines".into(),
    })
    .expect("encodes");
    assert_eq!(line.matches('\n').count(), 1, "{line:?}");
}

#[test]
fn parse_line_tolerates_surrounding_whitespace() {
    assert_eq!(
        PluginMessage::parse_line("  {\"type\":\"ready\",\"protocol\":1}\r\n"),
        Ok(PluginMessage::Ready { protocol: 1 })
    );
}

#[test]
fn garbage_is_invalid_json() {
    for line in ["", "not json", "{\"type\":"] {
        assert!(
            matches!(
                PluginMessage::parse_line(line),
                Err(LineError::InvalidJson(_))
            ),
            "{line:?}"
        );
    }
}

#[test]
fn an_object_without_a_string_type_is_malformed() {
    for line in [
        "{}",
        "[1,2]",
        "42",
        "{\"type\":1}",
        "{\"cmd\":\"next-track\"}",
    ] {
        assert!(
            matches!(
                PluginMessage::parse_line(line),
                Err(LineError::Malformed(_))
            ),
            "{line:?}"
        );
    }
}

#[test]
fn an_unknown_type_is_named_not_rejected_as_garbage() {
    assert_eq!(
        PluginMessage::parse_line("{\"type\":\"rumble\",\"strength\":3}"),
        Err(LineError::UnknownType("rumble".into()))
    );
    assert_eq!(
        HostMessage::parse_line("{\"type\":\"reboot\"}"),
        Err(LineError::UnknownType("reboot".into()))
    );
}

#[test]
fn a_known_type_with_wrong_fields_is_malformed() {
    for line in [
        "{\"type\":\"command\"}",
        "{\"type\":\"command\",\"cmd\":7}",
        "{\"type\":\"ready\",\"protocol\":\"one\"}",
        "{\"type\":\"log\",\"level\":\"loud\",\"msg\":\"x\"}",
    ] {
        assert!(
            matches!(
                PluginMessage::parse_line(line),
                Err(LineError::Malformed(_))
            ),
            "{line:?}"
        );
    }
}

#[test]
fn an_error_never_embeds_unbounded_input() {
    let huge = "x".repeat(60_000);
    for line in [
        format!(r#"{{"type":"log","level":"{huge}","msg":""}}"#),
        format!(r#"{{"type":"command","cmd":7,"junk":"{huge}"}}"#),
        format!("{{\"type\":\"{huge}"),
        format!("{huge} not json"),
    ] {
        let Err(error) = PluginMessage::parse_line(&line) else {
            panic!("accepted a bad line");
        };
        let text = error.to_string();
        assert!(text.len() < 400, "{} bytes: {error:?}", text.len());
    }
}

#[test]
fn a_capped_error_message_cuts_at_a_character_boundary() {
    let line = format!(
        r#"{{"type":"log","level":"{}","msg":""}}"#,
        "ä".repeat(5_000)
    );
    let Err(LineError::Malformed(text)) = PluginMessage::parse_line(&line) else {
        panic!("expected a malformed message");
    };
    assert!(text.ends_with('…'), "{text}");
    assert!(text.len() < 400);
}

#[test]
fn a_message_of_the_other_direction_is_unknown() {
    assert_eq!(
        PluginMessage::parse_line("{\"type\":\"shutdown\"}"),
        Err(LineError::UnknownType("shutdown".into()))
    );
    assert_eq!(
        HostMessage::parse_line("{\"type\":\"ready\",\"protocol\":1}"),
        Err(LineError::UnknownType("ready".into()))
    );
}

#[test]
fn extra_fields_on_a_known_type_are_ignored() {
    assert_eq!(
        PluginMessage::parse_line("{\"type\":\"command\",\"cmd\":\"back\",\"from\":\"knob\"}"),
        Ok(PluginMessage::Command { cmd: "back".into() })
    );
}

#[test]
fn every_declared_type_name_is_what_the_variants_serialize_to() {
    let hosts = [
        serde_json::to_value(HostMessage::Shutdown),
        serde_json::to_value(HostMessage::Hello {
            protocol: PROTOCOL,
            mestro: String::new(),
        }),
        serde_json::to_value(HostMessage::Config {
            values: serde_json::Map::new(),
        }),
        serde_json::to_value(HostMessage::State(StateFrame::default())),
    ];
    for value in hosts {
        let value = value.expect("serializes");
        let kind = value["type"].as_str().expect("tagged");
        assert!(HostMessage::TYPES.contains(&kind), "{kind}");
    }
    assert_eq!(HostMessage::TYPES.len(), 4);
    let plugins = [
        serde_json::to_value(PluginMessage::Ready { protocol: 1 }),
        serde_json::to_value(PluginMessage::Command { cmd: String::new() }),
        serde_json::to_value(PluginMessage::Log {
            level: LogLevel::Info,
            msg: String::new(),
        }),
    ];
    for value in plugins {
        let value = value.expect("serializes");
        let kind = value["type"].as_str().expect("tagged");
        assert!(PluginMessage::TYPES.contains(&kind), "{kind}");
    }
    assert_eq!(PluginMessage::TYPES.len(), 3);
}
