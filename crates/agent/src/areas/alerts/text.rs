use homepanel_protocol::areas::alerts::AlertEvent;
use serde_json::{Value, json};

const TITLE_CHARACTERS: usize = 200;
const DETAIL_CHARACTERS: usize = 700;
const IS_COMPONENTS_V2: u32 = 1 << 15;
const TEXT_DISPLAY: u8 = 10;
const SEPARATOR: u8 = 14;
const CONTAINER: u8 = 17;
/// Everything Discord reads as formatting, a link or a mention.
const DISCORD_SYNTAX: &str = "\\*_~`|[]()<>#@:-";

/// Decides the colour on Discord. The words always say the same.
#[derive(Clone, Copy, Debug)]
pub enum Tone {
    Problem,
    Good,
    Notice,
}

impl From<AlertEvent> for Tone {
    fn from(event: AlertEvent) -> Self {
        match event {
            AlertEvent::Started => Self::Problem,
            AlertEvent::Ended => Self::Good,
            AlertEvent::SignIn => Self::Notice,
        }
    }
}

/// What one alert says. The words come from system data, so they are cleaned here once.
#[derive(Clone, Debug)]
pub struct Message {
    pub at: i64,
    pub tone: Tone,
    pub headline: String,
    pub detail: String,
    pub server_name: String,
}

impl Message {
    pub fn new(at: i64, tone: Tone, headline: &str, detail: &str, server_name: &str) -> Self {
        Self {
            at,
            tone,
            headline: shorten(&single_line(headline), TITLE_CHARACTERS),
            detail: shorten(&printable(detail), DETAIL_CHARACTERS),
            server_name: single_line(server_name),
        }
    }

    /// The body of a message made of Discord's components, version 2.
    pub fn for_discord(&self) -> Value {
        let mut parts = vec![text_display(&format!("### {}", escape(&self.headline)))];
        if !self.detail.is_empty() {
            parts.push(text_display(&escape(&self.detail)));
        }
        parts.push(json!({ "type": SEPARATOR }));
        parts.push(text_display(&format!(
            "-# {}, <t:{}:f>",
            escape(&self.server_name),
            self.at
        )));
        let accent_color = match self.tone {
            Tone::Problem => 0xE5_48_4D,
            Tone::Good => 0x30_A4_6C,
            Tone::Notice => 0x35_57_D6,
        };

        json!({
            "flags": IS_COMPONENTS_V2,
            "allowed_mentions": { "parse": [] },
            "components": [{
                "type": CONTAINER,
                "accent_color": accent_color,
                "components": parts,
            }],
        })
    }

    pub fn subject(&self) -> String {
        format!("{} ({})", self.headline, self.server_name)
    }

    pub fn for_email(&self) -> String {
        let mut text = format!("{}\n", self.headline);
        if !self.detail.is_empty() {
            text.push_str(&format!("\n{}\n", self.detail));
        }
        text.push_str(&format!("\nSent by homepanel on {}.\n", self.server_name));

        text
    }
}

pub fn headline(event: AlertEvent, title: &str) -> String {
    match event {
        AlertEvent::Started => format!("Problem: {title}"),
        AlertEvent::Ended => format!("Ended: {title}"),
        AlertEvent::SignIn => title.to_owned(),
    }
}

/// Without line breaks, a text cannot add a header to a mail.
fn single_line(text: &str) -> String {
    let words: Vec<_> = text
        .split(|character: char| character.is_control() || character.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect();

    words.join(" ")
}

pub fn printable(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|character| *character == '\n' || !character.is_control())
        .collect()
}

pub fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }

    let mut short: String = text.chars().take(limit).collect();
    short.push_str("...");
    short
}

fn text_display(content: &str) -> Value {
    json!({ "type": TEXT_DISPLAY, "content": content })
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if DISCORD_SYNTAX.contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }

    escaped
}
