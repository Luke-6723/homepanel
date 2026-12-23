use std::{
    process::{ExitStatus, Stdio},
    time::Duration,
};

use homepanel_protocol::{
    AgentError,
    areas::logs::{LogEntry, LogFilter, LogPage},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{Child, ChildStdout, Command},
    time,
};

use super::entry::{self, ParsedEntry};
use crate::{areas::services::change::is_unit_name, command::NOTIFY_SOCKET};

const PAGE_SIZE: usize = 200;
/// Keeps an answer well below the largest message the agent may send.
const MAX_ANSWER_BYTES: usize = 400 * 1024;
const MAX_LINE_BYTES: usize = 1024 * 1024;
const MAX_ERROR_BYTES: u64 = 4096;
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
const MAX_TEXT_CHARACTERS: usize = 200;
/// Less than the web service waits for an answer.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(100);
/// Groups the entries of a busy moment into one message.
const GATHER_TIME: Duration = Duration::from_millis(200);

pub async fn read_page(filter: &LogFilter, before: Option<&str>) -> Result<LogPage, AgentError> {
    let position = before.map(Position::parse).transpose()?;

    time::timeout(SEARCH_TIMEOUT, collect_page(filter, position))
        .await
        .unwrap_or_else(|_| {
            Err(invalid(
                "This search takes too long. Choose a unit or a shorter time.",
            ))
        })
}

async fn collect_page(
    filter: &LogFilter,
    position: Option<Position<'_>>,
) -> Result<LogPage, AgentError> {
    let until = latest_time(filter, position.as_ref());
    let mut arguments = filter_arguments(filter)?;
    arguments.push("--reverse".to_owned());
    if let Some(since) = filter.since {
        arguments.push(format!("--since=@{since}"));
    }
    if let Some(until) = until {
        arguments.push(format!(
            "--until=@{}.{:06}",
            until / MICROSECONDS_PER_SECOND,
            until % MICROSECONDS_PER_SECOND
        ));
    }

    let mut journal = Journal::start(&arguments)?;
    let mut page = LogPage {
        entries: Vec::new(),
        has_more: false,
    };
    let mut is_after_position = position.is_none();
    let mut size = 0;
    while let Some(ParsedEntry {
        entry,
        microseconds,
    }) = journal.next().await
    {
        // Without older entries, `journalctl` gives the oldest one it has.
        if until.is_some_and(|until| microseconds > until) {
            continue;
        }
        if let Some(position) = &position
            && !is_after_position
            && microseconds == position.microseconds
        {
            is_after_position = entry.cursor == position.cursor;
            continue;
        }

        size += size_of_entry(&entry);
        let is_full = page.entries.len() == PAGE_SIZE || size > MAX_ANSWER_BYTES;
        if is_full && !page.entries.is_empty() {
            page.has_more = true;
            return Ok(page);
        }
        page.entries.push(entry);
    }
    journal.finish().await?;

    Ok(page)
}

pub struct Follower {
    journal: Journal,
}

/// Sends what is written after `after`, or from now on. The times of the filter do not
/// apply.
pub fn follow(filter: &LogFilter, after: Option<&str>) -> Result<Follower, AgentError> {
    let mut arguments = filter_arguments(filter)?;
    arguments.push("--follow".to_owned());
    match after.map(Position::parse).transpose()? {
        Some(position) => {
            arguments.push("--lines=all".to_owned());
            arguments.push(format!("--after-cursor={}", position.cursor));
        }
        None => arguments.push("--lines=0".to_owned()),
    }

    Ok(Follower {
        journal: Journal::start(&arguments)?,
    })
}

impl Follower {
    /// Waits for at least one entry. `None` means that `journalctl` stopped.
    pub async fn next(&mut self) -> Option<Vec<LogEntry>> {
        let first = self.journal.next().await?.entry;
        let mut size = size_of_entry(&first);
        let mut entries = vec![first];
        let deadline = time::Instant::now() + GATHER_TIME;

        while entries.len() < PAGE_SIZE && size < MAX_ANSWER_BYTES {
            let Ok(Some(next)) = time::timeout_at(deadline, self.journal.next()).await else {
                break;
            };
            size += size_of_entry(&next.entry);
            entries.push(next.entry);
        }

        Some(entries)
    }
}

/// Where the previous page ended. A cursor is a list such as `s=1a;i=2b;t=3c`, with the
/// time in it.
struct Position<'a> {
    cursor: &'a str,
    microseconds: i64,
}

impl<'a> Position<'a> {
    fn parse(cursor: &'a str) -> Result<Self, AgentError> {
        let is_plain = cursor
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "=;".contains(character));
        let time = cursor
            .split(';')
            .find_map(|part| part.strip_prefix("t="))
            .and_then(|time| i64::from_str_radix(time, 16).ok());
        let (true, Some(microseconds)) = (is_plain, time) else {
            return Err(invalid("That place in the log is not valid."));
        };

        Ok(Self {
            cursor,
            microseconds,
        })
    }
}

/// `until` counts whole seconds, so everything within that second belongs to it.
fn latest_time(filter: &LogFilter, position: Option<&Position<'_>>) -> Option<i64> {
    let until = filter.until.map(|until| {
        until
            .saturating_add(1)
            .saturating_mul(MICROSECONDS_PER_SECOND)
            - 1
    });
    let position = position.map(|position| position.microseconds);

    until.into_iter().chain(position).min()
}

pub fn filter_arguments(filter: &LogFilter) -> Result<Vec<String>, AgentError> {
    let mut arguments = vec![
        "--output=json".to_owned(),
        "--all".to_owned(),
        "--quiet".to_owned(),
        "--no-pager".to_owned(),
        format!("--output-fields={}", entry::FIELDS),
    ];

    for time in [filter.since, filter.until].into_iter().flatten() {
        if time < 0 {
            return Err(invalid("The time is not valid."));
        }
    }
    if let (Some(since), Some(until)) = (filter.since, filter.until)
        && since > until
    {
        return Err(invalid("The start must be before the end."));
    }
    if let Some(unit) = &filter.unit {
        if !is_unit_name(unit) {
            return Err(invalid("That is not the name of a unit."));
        }
        arguments.push(format!("--unit={unit}"));
    }
    if let Some(priority) = filter.priority {
        arguments.push(format!("--priority={}", priority as u8));
    }
    if let Some(text) = &filter.text {
        if text.chars().count() > MAX_TEXT_CHARACTERS || text.chars().any(char::is_control) {
            return Err(invalid("The text to search for is not valid."));
        }
        arguments.push(format!("--grep={}", to_literal_pattern(text)));
        arguments.push("--case-sensitive=no".to_owned());
    }

    Ok(arguments)
}

/// `journalctl` searches with regular expressions. People search for plain text.
fn to_literal_pattern(text: &str) -> String {
    format!("\\Q{}\\E", text.replace("\\E", "\\E\\\\E\\Q"))
}

fn invalid(message: &str) -> AgentError {
    AgentError::InvalidInput(message.to_owned())
}

fn size_of_entry(entry: &LogEntry) -> usize {
    serde_json::to_vec(entry).map_or(0, |json| json.len())
}

/// A running `journalctl`. Dropping it stops the process.
struct Journal {
    child: Child,
    output: BufReader<ChildStdout>,
    line: Vec<u8>,
    is_line_too_long: bool,
}

impl Journal {
    fn start(arguments: &[String]) -> Result<Self, AgentError> {
        let mut child = Command::new("journalctl")
            .env_remove(NOTIFY_SOCKET)
            .args(arguments)
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| failure(error.to_string()))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| failure("its output is missing".to_owned()))?;

        Ok(Self {
            child,
            output: BufReader::new(output),
            line: Vec::new(),
            is_line_too_long: false,
        })
    }

    /// Nothing is lost when this is cancelled: a half line stays in `self.line`.
    async fn next(&mut self) -> Option<ParsedEntry> {
        loop {
            let line = self.next_line().await?;
            if let Some(entry) = entry::parse(&line) {
                return Some(entry);
            }
        }
    }

    async fn next_line(&mut self) -> Option<Vec<u8>> {
        loop {
            let available = self.output.fill_buf().await.ok()?;
            if available.is_empty() {
                return None;
            }
            let end = available.iter().position(|byte| *byte == b'\n');
            let part = &available[..end.unwrap_or(available.len())];
            if self.line.len() + part.len() > MAX_LINE_BYTES {
                self.is_line_too_long = true;
                self.line.clear();
            }
            if !self.is_line_too_long {
                self.line.extend_from_slice(part);
            }

            let used = part.len() + usize::from(end.is_some());
            self.output.consume(used);
            if end.is_some() {
                self.is_line_too_long = false;
                return Some(std::mem::take(&mut self.line));
            }
        }
    }

    /// `journalctl` also fails when it finds nothing, but then it does not say why.
    async fn finish(mut self) -> Result<(), AgentError> {
        let mut message = String::new();
        if let Some(errors) = self.child.stderr.take() {
            errors
                .take(MAX_ERROR_BYTES)
                .read_to_string(&mut message)
                .await
                .map_err(|error| failure(error.to_string()))?;
        }
        let status = self.child.wait().await;
        let has_failed = !status.as_ref().is_ok_and(ExitStatus::success);
        if has_failed && !message.trim().is_empty() {
            return Err(failure(message.trim().to_owned()));
        }

        Ok(())
    }
}

fn failure(detail: String) -> AgentError {
    AgentError::ToolFailed {
        message: "The log could not be read.".to_owned(),
        detail,
    }
}
