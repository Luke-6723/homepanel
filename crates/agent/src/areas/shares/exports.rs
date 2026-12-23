//! Reads and edits text in the format of `/etc/exports`. An edit rewrites the lines of
//! one export and keeps what homepanel does not know.

use std::ops::Range;

use homepanel_protocol::areas::shares::{ExportClient, ExportSettings};

/// One export, which can cover several lines that end in a backslash.
pub struct Entry {
    lines: Range<usize>,
    path_as_written: String,
    pub settings: ExportSettings,
    /// Options for every client, for example `-sync,ro`.
    pub defaults: String,
    clients_as_written: Vec<String>,
    comment: String,
}

impl Entry {
    /// Counted from 1, like editors do.
    pub fn line(&self) -> usize {
        self.lines.start + 1
    }

    /// The host and the options of each client.
    pub fn clients_as_written(&self) -> impl Iterator<Item = (&str, &str)> {
        self.clients_as_written
            .iter()
            .map(|word| word.split_once('(').unwrap_or((word, "")))
    }
}

pub fn parse(text: &str) -> Vec<Entry> {
    let lines: Vec<_> = text.lines().collect();
    let mut entries = Vec::new();

    let mut index = 0;
    while index < lines.len() {
        let start = index;
        let mut whole = lines[index].to_owned();
        index += 1;
        while whole.ends_with('\\') && index < lines.len() {
            whole.pop();
            whole.push(' ');
            whole.push_str(lines[index]);
            index += 1;
        }
        entries.extend(parse_entry(&whole, start..index));
    }

    entries
}

fn parse_entry(line: &str, lines: Range<usize>) -> Option<Entry> {
    let (words, comment) = split_words(line);
    let mut words = words.into_iter().peekable();
    let path_as_written = words.next()?;
    let defaults = words
        .next_if(|word| word.starts_with('-'))
        .unwrap_or_default();
    let clients_as_written: Vec<_> = words.collect();
    let is_writable_by_default = writable(&defaults[defaults.len().min(1)..]).unwrap_or(false);
    let clients = clients_as_written
        .iter()
        .map(|word| parse_client(word, is_writable_by_default))
        .collect();

    Some(Entry {
        lines,
        settings: ExportSettings {
            path: decode_path(&path_as_written),
            clients,
        },
        path_as_written,
        defaults,
        clients_as_written,
        comment,
    })
}

/// Splits at spaces outside quotes. The comment starts at a word that begins with `#`.
fn split_words(line: &str) -> (Vec<String>, String) {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut is_quoted = false;

    for (index, character) in line.char_indices() {
        if character == '#' && word.is_empty() && !is_quoted {
            return (words, line[index..].trim_end().to_owned());
        }
        if character.is_whitespace() && !is_quoted {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        if character == '"' {
            is_quoted = !is_quoted;
        }
        word.push(character);
    }
    if !word.is_empty() {
        words.push(word);
    }

    (words, String::new())
}

fn parse_client(word: &str, is_writable_by_default: bool) -> ExportClient {
    let (host, options) = word.split_once('(').unwrap_or((word, ""));
    let options = options.trim_end_matches(')');
    let other: Vec<_> = options
        .split(',')
        .filter(|option| !["rw", "ro", ""].contains(option))
        .collect();

    ExportClient {
        host: host.to_owned(),
        is_writable: writable(options).unwrap_or(is_writable_by_default),
        options: other.join(","),
    }
}

/// The last of `rw` and `ro` counts.
fn writable(options: &str) -> Option<bool> {
    options.split(',').rev().find_map(|option| match option {
        "rw" => Some(true),
        "ro" => Some(false),
        _ => None,
    })
}

/// Paths can be in quotes, and any character can be written as `\040`.
pub fn decode_path(written: &str) -> String {
    let bytes = written.trim_matches('"').as_bytes();
    let mut path = Vec::with_capacity(bytes.len());

    let mut index = 0;
    while index < bytes.len() {
        let code = bytes
            .get(index + 1..index + 4)
            .filter(|_| bytes[index] == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(byte) => {
                path.push(byte);
                index += 4;
            }
            None => {
                path.push(bytes[index]);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&path).into_owned()
}

fn encode_path(path: &str) -> String {
    let mut written = String::with_capacity(path.len());
    for character in path.chars() {
        if character.is_ascii_whitespace() || ['"', '#', '\\'].contains(&character) {
            written.push_str(&format!("\\{:03o}", u32::from(character)));
            continue;
        }
        written.push(character);
    }

    written
}

fn write_client(client: &ExportClient) -> String {
    let access = if client.is_writable { "rw" } else { "ro" };
    if client.options.is_empty() {
        return format!("{}({access})", client.host);
    }

    format!("{}({access},{})", client.host, client.options)
}

/// One line without its end. Parts of `original` that did not change stay as written.
pub fn write_entry(settings: &ExportSettings, original: Option<&Entry>) -> String {
    let mut words = vec![encode_path(&settings.path)];
    if let Some(entry) = original {
        if entry.settings.path == settings.path {
            words[0].clone_from(&entry.path_as_written);
        }
        if !entry.defaults.is_empty() {
            words.push(entry.defaults.clone());
        }
    }

    for client in &settings.clients {
        let as_written = original.and_then(|entry| {
            let known = entry.settings.clients.iter();
            let mut pairs = known.zip(&entry.clients_as_written);
            pairs.find(|(known, _)| *known == client)
        });
        words.push(as_written.map_or_else(|| write_client(client), |(_, word)| word.clone()));
    }
    if let Some(entry) = original
        && !entry.comment.is_empty()
    {
        words.push(entry.comment.clone());
    }

    words.join(" ")
}

pub fn append(text: &str, line: &str) -> String {
    let mut result = text.to_owned();
    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str(line);
    result.push('\n');

    result
}

/// Without a `line` the export is removed.
pub fn replace(text: &str, entry: &Entry, line: Option<&str>) -> String {
    let mut result = String::with_capacity(text.len());
    for (index, original) in text.split_inclusive('\n').enumerate() {
        if !entry.lines.contains(&index) {
            result.push_str(original);
            continue;
        }
        if let Some(line) = line
            && index == entry.lines.start
        {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}
