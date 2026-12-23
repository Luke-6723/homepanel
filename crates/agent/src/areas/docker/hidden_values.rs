//! Keeps environment values out of what the page shows by default and out of error
//! messages. A compose file that does not parse must work too, so this goes by lines.

use std::ops::Range;

use super::dotenv;

const HIDDEN: &str = "(hidden)";
/// Shorter values cannot be told apart from ordinary text in a message.
const MIN_LENGTH: usize = 4;
const TELLING_WORDS: [&str; 3] = ["pass", "secret", "token"];

/// The lines under an `environment:` key.
struct Block {
    key_indent: usize,
    entry_indent: Option<usize>,
}

/// Returns the compose file without its values, and whether anything was hidden.
pub fn mask(text: &str) -> (String, bool) {
    let mut masked = String::new();
    let mut position = 0;
    let ranges = value_ranges(text);

    for range in &ranges {
        masked.push_str(&text[position..range.start]);
        masked.push_str(HIDDEN);
        position = range.end;
    }
    masked.push_str(&text[position..]);

    (masked, !ranges.is_empty())
}

/// The values to keep out of messages about one stack.
#[derive(Default)]
pub struct HiddenValues(Vec<String>);

impl HiddenValues {
    /// Leaves out values that the compose file shows elsewhere, such as an image that
    /// has the same name as its database.
    pub fn collect(stack: &str, compose_texts: &[&str], variables_texts: &[&str]) -> Self {
        let mut values = Vec::new();
        let mut shown = stack.to_owned();

        for text in compose_texts {
            shown.push_str(&mask(text).0);
            for range in value_ranges(text) {
                push_forms(&mut values, &text[range]);
            }
        }
        for text in variables_texts {
            for (_, value) in dotenv::read(text) {
                values.extend(value.lines().map(str::to_owned));
                values.push(value);
            }
        }

        values.retain(|value| value.len() >= MIN_LENGTH && !shown.contains(value.as_str()));
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        values.dedup();

        Self(values)
    }

    pub fn hide(&self, message: &str) -> String {
        let mut message = without_quoted_variables(message);
        for value in &self.0 {
            message = message.replace(value.as_str(), HIDDEN);
        }

        message
    }
}

/// For a mistake in an env file, compose quotes the part that it did not understand.
fn without_quoted_variables(message: &str) -> String {
    let lines = message.lines().map(|line| {
        let Some(start) = line.find("failed to read ") else {
            return line.to_owned();
        };
        let after_path = line[start..]
            .find(": ")
            .map_or(line.len(), |end| start + end + 2);
        let place = line[after_path..]
            .split(':')
            .next()
            .filter(|place| place.starts_with("line "))
            .unwrap_or("it");

        format!("{}{place} is not valid", &line[..after_path])
    });

    lines.collect::<Vec<_>>().join("\n")
}

/// A message can quote a value with or without its YAML marks.
fn push_forms(values: &mut Vec<String>, raw: &str) {
    let is_mark = |character: char| "{}[]\"' ".contains(character);

    values.push(raw.to_owned());
    values.push(raw.trim_matches(is_mark).to_owned());
    if !raw.contains(['{', '[']) {
        return;
    }
    for item in raw.split(',') {
        if let Some((_, value)) = item.split_once([':', '=']) {
            values.push(value.trim_matches(is_mark).to_owned());
        }
    }
}

fn value_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut block: Option<Block> = None;
    let mut position = 0;

    for line in text.split_inclusive('\n') {
        let start = position;
        position += line.len();
        let content = line.trim();
        if content.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let is_item = content.starts_with("- ");

        if let Some(open) = &mut block {
            let is_inside = indent > open.key_indent || (indent == open.key_indent && is_item);
            if is_inside {
                let entry_indent = *open.entry_indent.get_or_insert(indent);
                let value = value_in_block(content, indent > entry_indent);
                push_range(&mut ranges, start + indent, content, value);
                continue;
            }
            block = None;
        }

        let Some((key, value_start)) = split_key(content) else {
            continue;
        };
        let key = key.to_lowercase();
        if key.contains("env") && !key.contains("env_file") {
            block = Some(Block {
                key_indent: indent,
                entry_indent: None,
            });
            push_range(&mut ranges, start + indent, content, Some(value_start));
        } else if is_telling(content) {
            push_range(&mut ranges, start + indent, content, Some(value_start));
        }
    }

    ranges
}

fn is_telling(content: &str) -> bool {
    let content = content.to_lowercase();

    TELLING_WORDS.iter().any(|word| content.contains(word))
}

/// Where the value starts. A line further in belongs to a value of several lines.
fn value_in_block(content: &str, is_continued: bool) -> Option<usize> {
    if is_continued || content.starts_with('#') {
        return Some(0);
    }
    if let Some(item) = content.strip_prefix("- ") {
        let separator = item.find('=')?;
        return Some(content.len() - item.len() + separator + 1);
    }

    Some(split_key(content).map_or(0, |(_, value_start)| value_start))
}

/// Splits `key: value`, also in a list, and `- value`.
fn split_key(content: &str) -> Option<(&str, usize)> {
    if let Some(separator) = content.find(": ") {
        return Some((&content[..separator], separator + 1));
    }
    if let Some(key) = content.strip_suffix(':') {
        return Some((key, content.len()));
    }

    content.starts_with("- ").then_some(("", 1))
}

fn push_range(
    ranges: &mut Vec<Range<usize>>,
    content_start: usize,
    content: &str,
    value_start: Option<usize>,
) {
    let Some(value_start) = value_start else {
        return;
    };
    let value = content[value_start..].trim_start();
    if value.is_empty() || is_reference(value) {
        return;
    }
    let end = content_start + content.len();

    ranges.push(end - value.len()..end);
}

/// `${NAME}` says where the value is, not what it is.
fn is_reference(value: &str) -> bool {
    let value = value.trim_matches(['"', '\'']);
    let Some(name) = value
        .strip_prefix("${")
        .and_then(|value| value.strip_suffix('}'))
    else {
        return false;
    };

    dotenv::is_name(name)
}
