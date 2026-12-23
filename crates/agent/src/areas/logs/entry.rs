use homepanel_protocol::areas::logs::{LogEntry, Priority};
use serde_json::{Map, Value};

/// The fields to ask `journalctl` for. It adds the cursor and time by itself.
pub const FIELDS: &str =
    "MESSAGE,PRIORITY,SYSLOG_IDENTIFIER,_COMM,_SYSTEMD_UNIT,UNIT,OBJECT_SYSTEMD_UNIT";
const MAX_MESSAGE_CHARACTERS: usize = 16 * 1024;
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
const ESCAPE: char = '\u{1b}';

pub struct ParsedEntry {
    pub entry: LogEntry,
    pub microseconds: i64,
}

/// Reads one line of `journalctl --output=json`.
pub fn parse(line: &[u8]) -> Option<ParsedEntry> {
    let fields: Map<String, Value> = serde_json::from_slice(line).ok()?;
    let text = |name: &str| {
        fields
            .get(name)
            .map(to_text)
            .filter(|text| !text.is_empty())
    };
    let microseconds: i64 = text("__REALTIME_TIMESTAMP")?.parse().ok()?;
    let full_message = without_control_characters(&text("MESSAGE").unwrap_or_default());
    let message: String = full_message.chars().take(MAX_MESSAGE_CHARACTERS).collect();

    Some(ParsedEntry {
        entry: LogEntry {
            cursor: text("__CURSOR")?,
            at: microseconds / MICROSECONDS_PER_SECOND,
            priority: to_priority(text("PRIORITY").as_deref()),
            source: text("SYSLOG_IDENTIFIER")
                .or_else(|| text("_COMM"))
                .unwrap_or_else(|| "unknown".to_owned()),
            unit: text("UNIT")
                .or_else(|| text("OBJECT_SYSTEMD_UNIT"))
                .or_else(|| text("_SYSTEMD_UNIT")),
            is_shortened: message.len() < full_message.len(),
            message,
        },
        microseconds,
    })
}

/// A field is text, a list of bytes when it is not plain text, or a list of values when
/// the program set it more than once.
fn to_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let bytes: Option<Vec<u8>> = items
                .iter()
                .map(|item| item.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                .collect();
            if let Some(bytes) = bytes {
                return String::from_utf8_lossy(&bytes).into_owned();
            }
            items.iter().map(to_text).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

fn to_priority(value: Option<&str>) -> Priority {
    match value {
        Some("0") => Priority::Emergency,
        Some("1") => Priority::Alert,
        Some("2") => Priority::Critical,
        Some("3") => Priority::Error,
        Some("4") => Priority::Warning,
        Some("5") => Priority::Notice,
        Some("7") => Priority::Debug,
        _ => Priority::Info,
    }
}

/// Removes colour codes, which many programs write to their log.
fn without_control_characters(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut characters = text.chars();

    while let Some(character) = characters.next() {
        if character == ESCAPE {
            skip_escape_sequence(&mut characters);
            continue;
        }
        if !character.is_control() || matches!(character, '\n' | '\t') {
            cleaned.push(character);
        }
    }

    cleaned
}

fn skip_escape_sequence(characters: &mut std::str::Chars<'_>) {
    if characters.next() != Some('[') {
        return;
    }
    characters.find(|character| ('@'..='~').contains(character));
}
