//! Reads and edits text in the format of `smb.conf`, which `net conf list` prints too.
//! An edit touches only the lines of the settings that change.

use std::ops::Range;

use homepanel_protocol::areas::shares::{Setting, ShareSettings};

pub const GLOBAL: &str = "global";
const DEFAULT_INDENT: &str = "   ";

struct Parameter {
    name: String,
    value: String,
    lines: Range<usize>,
}

struct Section {
    name: String,
    /// The line with the name. Settings before the first section have none.
    header: Option<usize>,
    parameters: Vec<Parameter>,
}

/// The settings that have their own field in the panel.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Field {
    Path,
    Comment,
    ReadOnly,
    GuestOk,
    Browseable,
    ValidUsers,
}

const FIELDS: [(Field, &str); 6] = [
    (Field::Path, "path"),
    (Field::Comment, "comment"),
    (Field::ReadOnly, "read only"),
    (Field::GuestOk, "guest ok"),
    (Field::Browseable, "browseable"),
    (Field::ValidUsers, "valid users"),
];

/// Samba ignores case and spaces in names.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The field a name stands for, and whether the name means the opposite.
fn field_of(name: &str) -> Option<(Field, bool)> {
    match normalize(name).as_str() {
        "path" | "directory" => Some((Field::Path, false)),
        "comment" => Some((Field::Comment, false)),
        "readonly" => Some((Field::ReadOnly, false)),
        "writable" | "writeable" | "writeok" => Some((Field::ReadOnly, true)),
        "guestok" | "public" => Some((Field::GuestOk, false)),
        "browseable" | "browsable" => Some((Field::Browseable, false)),
        "validusers" => Some((Field::ValidUsers, false)),
        _ => None,
    }
}

pub fn has_own_field(name: &str) -> bool {
    field_of(name).is_some()
}

pub fn is_same_name(first: &str, second: &str) -> bool {
    first.trim().to_lowercase() == second.trim().to_lowercase()
}

fn is_true(value: &str) -> bool {
    ["yes", "true", "on", "1"].contains(&value.to_lowercase().as_str())
}

fn yes_or_no(value: bool) -> &'static str {
    if value {
        return "yes";
    }

    "no"
}

fn parse(text: &str) -> Vec<Section> {
    let lines: Vec<_> = text.lines().collect();
    let mut sections = vec![Section {
        name: GLOBAL.to_owned(),
        header: None,
        parameters: Vec::new(),
    }];

    let mut index = 0;
    while index < lines.len() {
        let start = index;
        let line = lines[index].trim();
        index += 1;
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            sections.push(Section {
                name: name.split(']').next().unwrap_or_default().trim().to_owned(),
                header: Some(start),
                parameters: Vec::new(),
            });
            continue;
        }

        // A backslash at the end continues the setting on the next line.
        let mut whole = line.to_owned();
        while whole.ends_with('\\') && index < lines.len() {
            whole.pop();
            whole.push_str(lines[index].trim());
            index += 1;
        }
        if let Some((name, value)) = whole.split_once('=')
            && let Some(section) = sections.last_mut()
        {
            section.parameters.push(Parameter {
                name: name.trim().to_owned(),
                value: value.trim().to_owned(),
                lines: start..index,
            });
        }
    }

    sections
}

/// Every setting of a section. A section can be split over several places.
fn parameters_of<'a>(
    sections: &'a [Section],
    name: &'a str,
) -> impl DoubleEndedIterator<Item = &'a Parameter> {
    sections
        .iter()
        .filter(move |section| is_same_name(&section.name, name))
        .flat_map(|section| &section.parameters)
}

pub fn section_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for section in parse(text) {
        let is_known = names.iter().any(|name| is_same_name(name, &section.name));
        if section.header.is_some() && !is_known && !is_same_name(&section.name, GLOBAL) {
            names.push(section.name);
        }
    }

    names
}

/// Whether Samba reads the registry as well as this file.
pub fn uses_registry(text: &str) -> bool {
    let sections = parse(text);

    parameters_of(&sections, GLOBAL).any(|parameter| {
        let value = parameter.value.to_lowercase();
        match normalize(&parameter.name).as_str() {
            "include" | "configbackend" => value == "registry",
            "registryshares" => is_true(&value),
            _ => false,
        }
    })
}

/// Adds the registry at the end of the global settings, so that it can override them.
pub fn with_registry(text: &str) -> String {
    let sections = parse(text);
    let Some(global) = sections
        .iter()
        .rfind(|section| section.header.is_some() && is_same_name(&section.name, GLOBAL))
    else {
        return format!("[global]\n{DEFAULT_INDENT}include = registry\n\n{text}");
    };
    let lines: Vec<_> = text.lines().collect();
    let mut edits = Edits::default();
    edits.insert(global, &lines, "include", "registry");

    edits.apply(text)
}

/// `defaults` are the texts whose global settings apply to a share that does not say
/// otherwise, the strongest last.
pub fn read_share(text: &str, name: &str, defaults: &[&str]) -> ShareSettings {
    let sections = parse(text);
    let global: Vec<_> = defaults.iter().map(|text| parse(text)).collect();
    let find = |field: Field| {
        let own = parameters_of(&sections, name);
        let inherited = global
            .iter()
            .flat_map(|sections| parameters_of(sections, GLOBAL));
        let all: Vec<_> = inherited.chain(own).collect();

        all.into_iter().rev().find_map(|parameter| {
            let (found, is_opposite) = field_of(&parameter.name)?;
            (found == field).then_some((parameter.value.as_str(), is_opposite))
        })
    };
    let text_of = |field| find(field).map_or(String::new(), |(value, _)| value.to_owned());
    let is_set = |field, default| {
        find(field).map_or(default, |(value, is_opposite)| {
            is_true(value) != is_opposite
        })
    };

    ShareSettings {
        path: text_of(Field::Path),
        comment: text_of(Field::Comment),
        is_writable: !is_set(Field::ReadOnly, true),
        allows_guests: is_set(Field::GuestOk, false),
        is_visible: is_set(Field::Browseable, true),
        valid_users: text_of(Field::ValidUsers),
        other: other_settings(&sections, name),
    }
}

/// The last one counts when a setting is there twice.
fn other_settings(sections: &[Section], name: &str) -> Vec<Setting> {
    let mut settings: Vec<Setting> = Vec::new();
    for parameter in parameters_of(sections, name) {
        if has_own_field(&parameter.name) {
            continue;
        }
        let wanted = normalize(&parameter.name);
        settings.retain(|setting| normalize(&setting.name) != wanted);
        settings.push(Setting {
            name: parameter.name.clone(),
            value: parameter.value.clone(),
        });
    }

    settings
}

fn value_of(settings: &ShareSettings, field: Field) -> String {
    match field {
        Field::Path => settings.path.clone(),
        Field::Comment => settings.comment.clone(),
        Field::ReadOnly => yes_or_no(!settings.is_writable).to_owned(),
        Field::GuestOk => yes_or_no(settings.allows_guests).to_owned(),
        Field::Browseable => yes_or_no(settings.is_visible).to_owned(),
        Field::ValidUsers => settings.valid_users.clone(),
    }
}

/// A whole new section.
pub fn write_share(name: &str, settings: &ShareSettings) -> String {
    let mut text = format!("[{name}]\n");
    for (field, field_name) in FIELDS {
        let value = value_of(settings, field);
        if !value.is_empty() {
            text.push_str(&format!("{DEFAULT_INDENT}{field_name} = {value}\n"));
        }
    }
    for setting in &settings.other {
        text.push_str(&format!(
            "{DEFAULT_INDENT}{} = {}\n",
            setting.name, setting.value
        ));
    }

    text
}

/// Replaced lines and new lines, by line number in the original.
#[derive(Default)]
struct Edits {
    replaced: Vec<(Range<usize>, String)>,
}

impl Edits {
    fn replace(&mut self, parameter: &Parameter, lines: &[&str], value: &str) {
        let indent = indent_of(lines[parameter.lines.start]);
        let line = format!("{indent}{} = {value}\n", parameter.name);
        self.replaced.push((parameter.lines.clone(), line));
    }

    fn remove(&mut self, lines: Range<usize>) {
        self.replaced.push((lines, String::new()));
    }

    fn insert(&mut self, section: &Section, lines: &[&str], name: &str, value: &str) {
        let (mut at, mut indent) = (section.header.map_or(0, |line| line + 1), DEFAULT_INDENT);
        if let Some(last) = section.parameters.last() {
            at = last.lines.end;
            indent = indent_of(lines[last.lines.start]);
        }
        self.replaced
            .push((at..at, format!("{indent}{name} = {value}\n")));
    }

    fn apply(mut self, text: &str) -> String {
        let mut lines = text.split_inclusive('\n').enumerate().peekable();
        let mut result = String::with_capacity(text.len());
        self.replaced.sort_by_key(|(range, _)| range.start);

        for (range, new_text) in self.replaced {
            while let Some((_, line)) = lines.next_if(|(index, _)| *index < range.start) {
                result.push_str(line);
            }
            if !new_text.is_empty() && !result.is_empty() && !result.ends_with('\n') {
                result.push('\n');
            }
            result.push_str(&new_text);
            while lines.next_if(|(index, _)| *index < range.end).is_some() {}
        }
        result.extend(lines.map(|(_, line)| line));

        result
    }
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// Changes only what differs between `current` and `wanted`.
pub fn change_share(
    text: &str,
    name: &str,
    current: &ShareSettings,
    wanted: &ShareSettings,
) -> String {
    let sections = parse(text);
    let lines: Vec<_> = text.lines().collect();
    let Some(last_section) = sections
        .iter()
        .rfind(|section| is_same_name(&section.name, name))
    else {
        return text.to_owned();
    };
    let mut edits = Edits::default();

    for (field, field_name) in FIELDS {
        let value = value_of(wanted, field);
        if value == value_of(current, field) {
            continue;
        }
        let known: Vec<_> = parameters_of(&sections, name)
            .filter(|parameter| field_of(&parameter.name).is_some_and(|(found, _)| found == field))
            .collect();
        let Some(last) = known.last() else {
            edits.insert(last_section, &lines, field_name, &value);
            continue;
        };
        if value.is_empty() {
            known
                .iter()
                .for_each(|parameter| edits.remove(parameter.lines.clone()));
            continue;
        }
        let is_opposite = field_of(&last.name).is_some_and(|(_, is_opposite)| is_opposite);
        let mut written = value;
        if is_opposite {
            written = yes_or_no(!is_true(&written)).to_owned();
        }
        edits.replace(last, &lines, &written);
    }

    for parameter in parameters_of(&sections, name) {
        let is_wanted = has_own_field(&parameter.name)
            || find_setting(&wanted.other, &parameter.name).is_some();
        if !is_wanted {
            edits.remove(parameter.lines.clone());
        }
    }
    for setting in &wanted.other {
        let known = find_setting(&current.other, &setting.name);
        if known.is_some_and(|known| known.value == setting.value) {
            continue;
        }
        let parameter = parameters_of(&sections, name)
            .rfind(|parameter| normalize(&parameter.name) == normalize(&setting.name));
        match parameter {
            Some(parameter) => edits.replace(parameter, &lines, &setting.value),
            None => edits.insert(last_section, &lines, &setting.name, &setting.value),
        }
    }

    edits.apply(text)
}

fn find_setting<'a>(settings: &'a [Setting], name: &str) -> Option<&'a Setting> {
    let wanted = normalize(name);

    settings
        .iter()
        .find(|setting| normalize(&setting.name) == wanted)
}

/// Comments after the last setting stay, because they often belong to what follows.
pub fn remove_share(text: &str, name: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    let mut edits = Edits::default();

    for section in parse(text) {
        let Some(header) = section.header else {
            continue;
        };
        if !is_same_name(&section.name, name) {
            continue;
        }
        let mut end = section
            .parameters
            .last()
            .map_or(header + 1, |parameter| parameter.lines.end);
        if lines.get(end).is_some_and(|line| line.trim().is_empty()) {
            end += 1;
        }
        edits.remove(header..end);
    }

    edits.apply(text)
}

/// The lines of one section, as they are.
pub fn section_text(text: &str, name: &str) -> Option<String> {
    let sections = parse(text);
    let position = sections
        .iter()
        .position(|section| section.header.is_some() && is_same_name(&section.name, name))?;
    let start = sections[position].header?;
    let end = sections
        .get(position + 1)
        .and_then(|next| next.header)
        .unwrap_or(usize::MAX);

    let section = text
        .split_inclusive('\n')
        .skip(start)
        .take(end.saturating_sub(start));
    Some(section.collect())
}
