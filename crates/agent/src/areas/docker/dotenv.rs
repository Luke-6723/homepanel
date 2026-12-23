//! Reads and changes the `.env` file beside a compose file, by the rules of compose.
//! Comments and lines that are not understood are kept.

enum Entry<'a> {
    Variable {
        name: &'a str,
        value: String,
        raw: &'a str,
    },
    Other(&'a str),
}

/// The variables in the order of the file. Of a repeated one, only the last counts.
pub fn read(text: &str) -> Vec<(String, String)> {
    let mut variables: Vec<(String, String)> = Vec::new();

    for entry in parse(text) {
        let Entry::Variable { name, value, .. } = entry else {
            continue;
        };
        match variables.iter_mut().find(|(known, _)| known == name) {
            Some(known) => known.1 = value,
            None => variables.push((name.to_owned(), value)),
        }
    }

    variables
}

/// Gives the file exactly these variables. Lines whose value stays the same are not
/// touched.
pub fn change(text: &str, variables: &[(&str, &str)]) -> String {
    let before = read(text);
    let mut written: Vec<&str> = Vec::new();
    let mut changed = String::new();

    for entry in parse(text) {
        match entry {
            Entry::Other(raw) => push_line(&mut changed, raw),
            Entry::Variable { name, raw, .. } => {
                let Some((_, wanted)) = variables.iter().find(|(known, _)| *known == name) else {
                    continue;
                };
                let is_same = before
                    .iter()
                    .any(|(known, value)| known == name && value == wanted);
                if is_same {
                    push_line(&mut changed, raw);
                } else if !written.contains(&name) {
                    push_line(&mut changed, &format!("{name}={}", quote(wanted)));
                }
                written.push(name);
            }
        }
    }
    for (name, value) in variables {
        if !written.contains(name) {
            push_line(&mut changed, &format!("{name}={}", quote(value)));
        }
    }

    changed
}

pub fn is_name(name: &str) -> bool {
    let mut characters = name.chars();
    let starts_well = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');

    starts_well && characters.all(|next| next.is_ascii_alphanumeric() || "_.-".contains(next))
}

fn push_line(text: &mut String, line: &str) {
    text.push_str(line);
    if !line.ends_with('\n') {
        text.push('\n');
    }
}

fn parse(text: &str) -> Vec<Entry<'_>> {
    let mut entries = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        let (entry, length) = parse_entry(rest);
        entries.push(entry);
        rest = &rest[length..];
    }

    entries
}

fn parse_entry(rest: &str) -> (Entry<'_>, usize) {
    let line_length = rest.find('\n').map_or(rest.len(), |end| end + 1);
    let line = &rest[..line_length];
    let other = (Entry::Other(line), line_length);
    if line.trim_start().starts_with('#') {
        return other;
    }
    let Some(separator) = line.find(['=', ':']) else {
        return other;
    };
    let name = line[..separator].trim();
    let name = name.strip_prefix("export ").unwrap_or(name).trim();
    if !is_name(name) {
        return other;
    }

    let after = &rest[separator + 1..];
    let blanks = after.len() - after.trim_start_matches([' ', '\t']).len();
    let start = separator + 1 + blanks;
    let (value, length) = match rest[start..].chars().next() {
        Some(mark @ ('\'' | '"')) => {
            let Some((value, end)) = read_quoted(&rest[start + 1..], mark) else {
                return other;
            };
            let closed = start + 1 + end;
            let line_end = rest[closed..]
                .find('\n')
                .map_or(rest.len(), |end| closed + end + 1);
            (value, line_end)
        }
        _ => (read_plain(&line[separator + 1..]), line_length),
    };

    let entry = Entry::Variable {
        name,
        value,
        raw: &rest[..length],
    };
    (entry, length)
}

fn read_plain(text: &str) -> String {
    let end = text
        .find(" #")
        .or_else(|| text.find("\t#"))
        .unwrap_or(text.len());

    text[..end].trim().to_owned()
}

/// Returns the value and the position after the closing mark.
fn read_quoted(text: &str, mark: char) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut characters = text.char_indices();

    while let Some((position, character)) = characters.next() {
        if character == mark {
            return Some((value, position + 1));
        }
        if character != '\\' {
            value.push(character);
            continue;
        }

        let (_, escaped) = characters.next()?;
        match (mark, escaped) {
            ('\'', '\'') => value.push('\''),
            ('"', 'n') => value.push('\n'),
            ('"', 'r') => value.push('\r'),
            ('"', 't') => value.push('\t'),
            ('"', '"' | '\\' | '$') => value.push(escaped),
            _ => value.extend(['\\', escaped]),
        }
    }

    None
}

/// Writes a value so that compose reads back exactly this text.
fn quote(value: &str) -> String {
    let is_plain =
        |character: char| character.is_ascii_alphanumeric() || "_-./:@%+,=".contains(character);
    if value.chars().all(is_plain) {
        return value.to_owned();
    }
    if !value.contains('\'') && !value.contains('\\') {
        return format!("'{value}'");
    }

    let mut quoted = String::from("\"");
    for character in value.chars() {
        if matches!(character, '"' | '\\' | '$') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');

    quoted
}
