//! Reads `/etc/fstab` and changes single fields of it. Everything else in the file stays
//! byte for byte as it was.

use std::{collections::BTreeSet, io::Write, ops::Range, path::Path, time::Duration};

use tempfile::NamedTempFile;

use crate::command;

const VERIFY_LIMIT: Duration = Duration::from_secs(60);
const PARSE_ERROR: &str = "parse error at line";
const SOURCE: usize = 0;
const OPTIONS: usize = 3;
const FIELDS: usize = 4;

/// One mount in the file, with escapes such as `\040` decoded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub source: String,
    pub mount_point: String,
    pub kind: String,
    pub options: String,
    fields: [Range<usize>; FIELDS],
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut start = 0;
    let mut entries = Vec::new();

    for line in text.split_inclusive('\n') {
        entries.extend(parse_line(line, start));
        start += line.len();
    }

    entries
}

fn parse_line(line: &str, start: usize) -> Option<Entry> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let line_start = line.as_ptr() as usize;
    let mut fields = line.split_ascii_whitespace().map(|field| {
        let from = start + (field.as_ptr() as usize - line_start);
        (unescape(field), from..from + field.len())
    });
    let (source, source_range) = fields.next()?;
    let (mount_point, mount_range) = fields.next()?;
    let (kind, kind_range) = fields.next()?;
    let end = kind_range.end;
    let (options, options_range) = fields.next().unwrap_or((String::new(), end..end));

    Some(Entry {
        source,
        mount_point,
        kind,
        options,
        fields: [source_range, mount_range, kind_range, options_range],
    })
}

/// Returns the text with the source and options of one entry replaced.
pub fn replace(text: &str, entry: &Entry, source: &str, options: &str) -> String {
    let mut changed = text.to_owned();
    if options != entry.options {
        let range = entry.fields[OPTIONS].clone();
        let mut written = escape(options);
        if range.is_empty() {
            written.insert(0, ' ');
        }
        changed.replace_range(range, &written);
    }
    if source != entry.source {
        changed.replace_range(entry.fields[SOURCE].clone(), &escape(source));
    }

    changed
}

pub fn append(text: &str, line: &str) -> String {
    let mut changed = text.to_owned();
    if !changed.is_empty() && !changed.ends_with('\n') {
        changed.push('\n');
    }
    changed.push_str(line);
    changed.push('\n');

    changed
}

/// The line that mounts a prepared disk at every start.
pub fn disk_line(uuid: &str, mount_point: &str) -> String {
    format!(
        "UUID={uuid} {} ext4 defaults,nofail 0 2",
        escape(mount_point)
    )
}

pub fn unescape(field: &str) -> String {
    let mut bytes = Vec::with_capacity(field.len());
    let mut rest = field.as_bytes();

    while let Some((&first, after)) = rest.split_first() {
        let code = after
            .get(..3)
            .filter(|_| first == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[3..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

fn escape(field: &str) -> String {
    field
        .replace('\\', "\\134")
        .replace(' ', "\\040")
        .replace('\t', "\\011")
        .replace('\n', "\\012")
}

/// The last value of an option, because later ones win.
pub fn option<'a>(options: &'a str, name: &str) -> Option<&'a str> {
    options
        .split(',')
        .filter_map(|option| option.split_once('='))
        .rfind(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

pub fn set_option(options: &str, name: &str, value: &str) -> String {
    let mut parts: Vec<String> = options
        .split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let changed = format!("{name}={value}");
    let position = parts
        .iter()
        .rposition(|part| part.split_once('=').is_some_and(|(key, _)| key == name));
    match position {
        Some(position) => parts[position] = changed,
        None => parts.push(changed),
    }

    parts.join(",")
}

/// Refuses a new version of the file that `findmnt` finds errors in. Errors that the
/// current file already has, for example a disk that is not connected, do not count.
pub fn verify(current: &Path, candidate: &Path) -> Result<(), String> {
    let known = errors_in(current)?;
    let new: Vec<_> = errors_in(candidate)?.difference(&known).cloned().collect();
    if new.is_empty() {
        return Ok(());
    }

    Err(new.join("\n"))
}

/// Checks a new version that names a disk or folder which does not exist yet: every line
/// must be readable, and one of them must be for `mount_point`.
pub fn verify_format(current: &Path, changed: &str, mount_point: &str) -> Result<(), String> {
    let describe = |error: std::io::Error| error.to_string();
    let mut candidate = NamedTempFile::new().map_err(describe)?;
    candidate.write_all(changed.as_bytes()).map_err(describe)?;

    let known = errors_in(current)?;
    let errors = errors_in(candidate.path())?;
    if let Some(error) = errors
        .difference(&known)
        .find(|error| error.contains(PARSE_ERROR))
    {
        return Err(error.clone());
    }
    let has_line = parse(changed)
        .iter()
        .any(|entry| entry.mount_point == mount_point);
    if has_line {
        return Ok(());
    }

    Err("The new line in fstab would be for another folder.".to_owned())
}

fn errors_in(path: &Path) -> Result<BTreeSet<String>, String> {
    let path = path
        .to_str()
        .ok_or_else(|| "The path of the file is not readable text.".to_owned())?;
    let arguments = ["--verify", "--tab-file", path];
    let report = command::run_check("findmnt", &arguments, VERIFY_LIMIT)?;
    // It ends with a count of what it found. Without one it did not get that far.
    let is_complete = report.contains(" parse error") || report.contains("Success");
    if !is_complete {
        return Err(report.trim().to_owned());
    }

    Ok(collect_errors(&report, path))
}

/// The report lists findings under the mount point they belong to.
fn collect_errors(report: &str, path: &str) -> BTreeSet<String> {
    let mut mount_point = "";
    let mut errors = BTreeSet::new();

    for line in report.lines() {
        if line.contains(PARSE_ERROR) {
            errors.insert(line.replace(path, "the file"));
        }
        if !line.starts_with(' ') {
            mount_point = line;
        }
        if let Some((_, message)) = line.split_once("[E]") {
            errors.insert(format!("{mount_point}: {}", message.trim()));
        }
    }

    errors
}
