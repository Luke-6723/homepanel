#![allow(clippy::unwrap_used)]

use homepanel_agent::areas::logs::{entry, journal};
use homepanel_protocol::{
    AgentError,
    areas::logs::{LogFilter, Priority},
};

fn parse(line: &str) -> entry::ParsedEntry {
    entry::parse(line.as_bytes()).unwrap()
}

#[test]
fn an_entry_is_read_from_the_journal() {
    let parsed = parse(
        r#"{"__CURSOR":"s=1;t=2","__REALTIME_TIMESTAMP":"1700000000123456","PRIORITY":"4",
            "SYSLOG_IDENTIFIER":"systemd","UNIT":"example.service","_SYSTEMD_UNIT":"init.scope",
            "MESSAGE":"Low space"}"#,
    );

    assert_eq!(parsed.microseconds, 1_700_000_000_123_456);
    assert_eq!(parsed.entry.at, 1_700_000_000);
    assert_eq!(parsed.entry.priority, Priority::Warning);
    assert_eq!(parsed.entry.source, "systemd");
    assert_eq!(parsed.entry.unit.as_deref(), Some("example.service"));
    assert_eq!(parsed.entry.message, "Low space");
}

#[test]
fn a_message_of_bytes_or_with_colour_codes_becomes_plain_text() {
    let bytes = parse(
        r#"{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1","MESSAGE":[27,91,51,49,109,104,105,255]}"#,
    );
    let repeated =
        parse(r#"{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1","MESSAGE":["one\u0007","two"]}"#);
    let missing = parse(r#"{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1"}"#);

    assert_eq!(bytes.entry.message, "hi\u{fffd}");
    assert_eq!(repeated.entry.message, "one\ntwo");
    assert_eq!(missing.entry.message, "");
    assert_eq!(missing.entry.source, "unknown");
}

#[test]
fn a_very_long_message_is_shortened() {
    let long = "x".repeat(100_000);
    let parsed = parse(&format!(
        r#"{{"__CURSOR":"c","__REALTIME_TIMESTAMP":"1","MESSAGE":"{long}"}}"#
    ));

    assert!(parsed.entry.is_shortened);
    assert_eq!(parsed.entry.message.len(), 16 * 1024);
}

#[test]
fn filters_become_arguments_that_cannot_be_options_or_patterns() {
    let filter = LogFilter {
        unit: Some("example.service".to_owned()),
        priority: Some(Priority::Error),
        text: Some("--help .* \\E(".to_owned()),
        ..LogFilter::default()
    };

    let arguments = journal::filter_arguments(&filter).unwrap();

    assert!(arguments.contains(&"--unit=example.service".to_owned()));
    assert!(arguments.contains(&"--priority=3".to_owned()));
    assert!(arguments.contains(&"--grep=\\Q--help .* \\E\\\\E\\Q(\\E".to_owned()));
}

#[test]
fn filters_that_make_no_sense_are_refused() {
    let filters = [
        LogFilter {
            unit: Some("*".to_owned()),
            ..LogFilter::default()
        },
        LogFilter {
            text: Some("a\0b".to_owned()),
            ..LogFilter::default()
        },
        LogFilter {
            since: Some(2),
            until: Some(1),
            ..LogFilter::default()
        },
        LogFilter {
            since: Some(-1),
            ..LogFilter::default()
        },
    ];

    for filter in filters {
        let result = journal::filter_arguments(&filter);
        assert!(matches!(result, Err(AgentError::InvalidInput(_))));
    }
}

#[tokio::test]
async fn a_place_in_the_log_must_look_like_one() {
    for cursor in ["", "s=1", "t=zz", "t=1 --file=/etc/shadow"] {
        let result = journal::read_page(&LogFilter::default(), Some(cursor)).await;
        assert!(
            matches!(result, Err(AgentError::InvalidInput(_))),
            "{cursor}"
        );
    }
}
