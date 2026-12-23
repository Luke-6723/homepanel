use homepanel_protocol::areas::alerts::AlertEvent;

const TITLE_CHARACTERS: usize = 200;
const DETAIL_CHARACTERS: usize = 700;
/// Everything Discord reads as formatting, a link or a mention.
const DISCORD_SYNTAX: &str = "\\*_~`|[]()<>#@:-";

/// What one alert says. The words come from system data, so they are cleaned here once.
#[derive(Clone, Debug)]
pub struct Message {
    pub at: i64,
    pub headline: String,
    pub detail: String,
    pub server_name: String,
}

impl Message {
    pub fn new(at: i64, headline: &str, detail: &str, server_name: &str) -> Self {
        Self {
            at,
            headline: shorten(&single_line(headline), TITLE_CHARACTERS),
            detail: shorten(&printable(detail), DETAIL_CHARACTERS),
            server_name: single_line(server_name),
        }
    }

    pub fn for_discord(&self) -> String {
        let mut text = format!(
            "**{}**\n{}, <t:{}:f>",
            escape(&self.headline),
            escape(&self.server_name),
            self.at
        );
        if !self.detail.is_empty() {
            text.push('\n');
            text.push_str(&escape(&self.detail));
        }

        text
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
