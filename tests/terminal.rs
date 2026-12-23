#![allow(clippy::unwrap_used)]

use std::{
    fs::{File, OpenOptions},
    future,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use homepanel_agent::{
    areas::terminal::{
        output::{Next, Output},
        page,
        pty::Pty,
        shell::{Connection, Shell},
    },
    stream::{StreamChannel, StreamError},
};
use homepanel_protocol::{
    StreamMessage,
    areas::terminal::{TerminalControl, TerminalEvent, TerminalSize},
    read_frame, write_frame,
};
use tokio::{
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    process::Command,
    task::JoinHandle,
    time,
};

const SIZE: TerminalSize = TerminalSize {
    columns: 80,
    rows: 24,
};
const KEPT_BYTES: usize = 256 * 1024;
const LIMIT: Duration = Duration::from_secs(10);
/// Like the page, which splits a large paste.
const PASTED_BYTES: usize = 16 * 1024;
const PASTED_LINE: &[u8; 32] = b"a line of a paste of many lines\r";

/// Runs a script on a terminal without root.
fn start(script: &str) -> (Arc<Shell>, JoinHandle<()>) {
    let pty = Pty::open(SIZE).unwrap();
    let end = || {
        let mut options = OpenOptions::new();
        Stdio::from(options.read(true).write(true).open(pty.path()).unwrap())
    };
    let mut child = Command::new("setsid")
        .args(["--ctty", "--wait", "sh", "-c", script])
        .stdin(end())
        .stdout(end())
        .stderr(end())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let shell = Arc::new(Shell::new(1, pty));
    let running = Arc::clone(&shell);
    let task = tokio::spawn(async move { running.run(&mut child, future::pending()).await });

    (shell, task)
}

async fn read_until(connection: &Connection, expected: &str) -> String {
    let mut text = String::new();
    while !text.contains(expected) {
        let next = time::timeout(Duration::from_secs(10), connection.next());
        let Next::Bytes(bytes) = next.await.unwrap() else {
            panic!("the terminal ended after {text:?}");
        };
        text.push_str(&String::from_utf8_lossy(&bytes));
    }

    text
}

/// The browser's end of a stream.
struct Page {
    from_agent: OwnedReadHalf,
    to_agent: OwnedWriteHalf,
    was_used: Arc<AtomicBool>,
    stream: JoinHandle<Result<(), StreamError>>,
}

impl Page {
    fn open(shell: &Arc<Shell>) -> Self {
        let (browser, agent) = UnixStream::pair().unwrap();
        let (from_agent, to_agent) = browser.into_split();
        let was_used = Arc::new(AtomicBool::new(false));
        let used = Arc::clone(&was_used);
        let shell = Arc::clone(shell);
        let stream = tokio::spawn(async move {
            let mark_used = || used.store(true, Ordering::Relaxed);
            page::serve(shell, SIZE, StreamChannel::new(agent), mark_used).await
        });

        Self {
            from_agent,
            to_agent,
            was_used,
            stream,
        }
    }

    /// Leaves like a closed tab and returns how the stream ended.
    async fn leave(self) -> Result<(), StreamError> {
        drop((self.from_agent, self.to_agent));

        in_time("the stream ends when the page leaves", self.stream)
            .await
            .unwrap()
    }
}

/// Fails the test instead of letting it hang.
async fn in_time<T>(what: &str, work: impl Future<Output = T>) -> T {
    match time::timeout(LIMIT, work).await {
        Ok(value) => value,
        Err(_) => panic!("took too long: {what}"),
    }
}

async fn send_input(to_agent: &mut OwnedWriteHalf, bytes: &[u8]) {
    let message = StreamMessage::Binary(bytes.to_vec());
    in_time(
        "the agent reads the message",
        write_frame(to_agent, &message),
    )
    .await
    .unwrap();
}

async fn send_control(to_agent: &mut OwnedWriteHalf, control: TerminalControl) {
    let message = StreamMessage::Text(serde_json::to_string(&control).unwrap());
    in_time(
        "the agent reads the message",
        write_frame(to_agent, &message),
    )
    .await
    .unwrap();
}

async fn next_message(from_agent: &mut OwnedReadHalf) -> StreamMessage {
    in_time("the agent sends a message", read_frame(from_agent))
        .await
        .unwrap()
}

/// Reads output without saying that it was shown, up to the next event.
async fn next_event(from_agent: &mut OwnedReadHalf) -> TerminalEvent {
    loop {
        if let StreamMessage::Text(text) = next_message(from_agent).await {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

async fn wait_until(is_true: impl Fn() -> bool) {
    in_time("the condition becomes true", async {
        while !is_true() {
            time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}

fn read_all(output: &mut Output, viewer: u64) -> Vec<u8> {
    let mut all = Vec::new();
    while let Next::Bytes(bytes) = output.next(viewer) {
        all.extend(bytes);
    }

    all
}

#[tokio::test]
async fn a_shell_gets_input_and_the_size_of_the_page() {
    let (shell, _task) = start("read line; echo \"got $line\"; stty size; read line");
    let size = TerminalSize {
        columns: 101,
        rows: 33,
    };
    let connection = Connection::new(Arc::clone(&shell), size).unwrap();

    shell.pty().write_all(b"hello\r").await.unwrap();

    let text = read_until(&connection, "33 101").await;
    assert!(text.contains("got hello"));
}

#[tokio::test]
async fn output_from_while_the_page_was_away_is_sent_when_it_returns() {
    let (shell, _task) = start("echo first; read line; echo second; read line");
    let connection = Connection::new(Arc::clone(&shell), SIZE).unwrap();
    read_until(&connection, "first").await;

    drop(connection);
    assert!(!shell.is_abandoned(Duration::from_secs(60)));
    shell.pty().write_all(b"\r").await.unwrap();
    time::sleep(Duration::from_millis(300)).await;
    assert!(shell.is_abandoned(Duration::from_millis(200)));

    let connection = Connection::new(Arc::clone(&shell), SIZE).unwrap();
    assert!(!shell.is_abandoned(Duration::ZERO));
    let text = read_until(&connection, "second").await;
    assert!(text.contains("first"));
}

#[tokio::test]
async fn the_newest_page_takes_the_terminal_over() {
    let (shell, _task) = start("read line");
    let older = Connection::new(Arc::clone(&shell), SIZE).unwrap();
    let waiting = tokio::spawn(async move { older.next().await });
    time::sleep(Duration::from_millis(50)).await;

    let newer = Connection::new(Arc::clone(&shell), SIZE).unwrap();

    assert_eq!(waiting.await.unwrap(), Next::Taken);
    shell.pty().write_all(b"typed").await.unwrap();
    read_until(&newer, "typed").await;
    assert!(!shell.is_abandoned(Duration::ZERO));
}

#[tokio::test]
async fn all_output_arrives_before_the_end() {
    let (shell, task) = start("seq 1 200000");
    let connection = Connection::new(shell, SIZE).unwrap();

    let text = read_until(&connection, "200000").await;

    assert_eq!(text.lines().count(), 200_000);
    task.await.unwrap();
    while let Next::Bytes(_) = connection.next().await {}
    assert_eq!(connection.next().await, Next::Ended);
}

#[tokio::test]
async fn closing_ends_a_shell_that_nobody_watches() {
    let (shell, task) = start("sleep 1000");

    shell.request_close();

    time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn a_program_that_does_not_read_a_paste_cannot_hold_the_stream() {
    let (shell, _task) = start("sleep 1000");
    let mut page = Page::open(&shell);
    for _ in 0..8 {
        send_input(&mut page.to_agent, &PASTED_LINE.repeat(PASTED_BYTES / 32)).await;
    }

    let size = TerminalSize {
        columns: 101,
        rows: 33,
    };
    send_control(&mut page.to_agent, TerminalControl::Resize(size)).await;
    send_control(&mut page.to_agent, TerminalControl::Used).await;
    let was_used = Arc::clone(&page.was_used);
    wait_until(|| was_used.load(Ordering::Relaxed)).await;
    let terminal = File::open(shell.pty().path()).unwrap();
    let current = rustix::termios::tcgetwinsize(&terminal).unwrap();
    assert_eq!((current.ws_col, current.ws_row), (101, 33));
    assert!(!shell.is_abandoned(Duration::ZERO));

    assert!(page.leave().await.is_err());
    wait_until(|| shell.is_abandoned(Duration::from_millis(100))).await;
}

#[tokio::test]
async fn a_large_paste_into_a_program_that_answers_arrives_whole() {
    let (shell, _task) = start("stty -echo; echo ready; cat");
    let mut page = Page::open(&shell);
    let mut output = Vec::new();
    while !output.ends_with(b"ready\r\n") {
        if let StreamMessage::Binary(bytes) = next_message(&mut page.from_agent).await {
            output.extend(bytes);
        }
    }

    // All of it is on its way before the page says that it has shown anything.
    let chunks = 100;
    let lines = chunks * PASTED_BYTES / PASTED_LINE.len();
    for _ in 0..chunks {
        send_input(&mut page.to_agent, &PASTED_LINE.repeat(PASTED_BYTES / 32)).await;
    }
    let mut pasted = Vec::new();
    while pasted.len() < lines * (PASTED_LINE.len() + 1) {
        if let StreamMessage::Binary(bytes) = next_message(&mut page.from_agent).await {
            let shown = TerminalControl::Received { bytes: bytes.len() };
            send_control(&mut page.to_agent, shown).await;
            pasted.extend(bytes);
        }
    }

    let line = [&PASTED_LINE[..PASTED_LINE.len() - 1], b"\r\n"].concat();
    assert!(pasted == line.repeat(lines));
}

#[tokio::test]
async fn a_page_that_shows_nothing_is_told_that_the_terminal_was_taken_over() {
    let (shell, _task) = start("yes");
    let mut older = Page::open(&shell);
    // It gets no more after this, because it never says that it has shown any.
    let quiet = Duration::from_millis(500);
    while let Ok(message) =
        time::timeout(quiet, read_frame::<StreamMessage>(&mut older.from_agent)).await
    {
        message.unwrap();
    }

    let _newer = Connection::new(Arc::clone(&shell), SIZE).unwrap();

    assert_eq!(
        next_event(&mut older.from_agent).await,
        TerminalEvent::Taken
    );
    time::timeout(LIMIT, older.stream)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn what_was_typed_just_before_the_page_left_reaches_the_shell() {
    let (shell, _task) = start("read line; echo \"got $line\"; read line");
    let mut page = Page::open(&shell);
    next_message(&mut page.from_agent).await;
    send_input(&mut page.to_agent, b"hello\r").await;

    assert!(page.leave().await.is_err());

    let connection = Connection::new(shell, SIZE).unwrap();
    read_until(&connection, "got hello").await;
}

#[tokio::test]
async fn input_that_nobody_reads_is_not_kept_without_limit() {
    let (shell, _task) = start("sleep 1000");
    let mut page = Page::open(&shell);
    let paste = StreamMessage::Binary(PASTED_LINE.repeat(PASTED_BYTES / 32));
    let endless = async { while write_frame(&mut page.to_agent, &paste).await.is_ok() {} };

    time::timeout(LIMIT, endless).await.unwrap();

    assert!(page.stream.await.unwrap().is_err());
    wait_until(|| shell.is_abandoned(Duration::ZERO)).await;
}

#[test]
fn only_recent_output_is_kept_and_it_starts_at_a_line() {
    let mut output = Output::default();
    for number in 0..100_000 {
        output.append(format!("line {number}\r\n").as_bytes());
    }

    let viewer = output.connect();
    let text = String::from_utf8(read_all(&mut output, viewer.number)).unwrap();

    assert_eq!(text.len(), viewer.replay_bytes);
    assert!(text.len() <= KEPT_BYTES && text.len() > KEPT_BYTES / 2);
    assert!(text.starts_with("line "));
    assert!(text.ends_with("line 99999\r\n"));
}

#[test]
fn a_slow_page_makes_the_shell_wait_and_a_missing_page_does_not() {
    let mut output = Output::default();
    let viewer = output.connect();
    output.append(&vec![b'x'; KEPT_BYTES * 3 / 4]);
    assert!(output.is_viewer_behind());

    read_all(&mut output, viewer.number);
    assert!(!output.is_viewer_behind());

    output.append(&vec![b'x'; KEPT_BYTES * 3 / 4]);
    output.disconnect(viewer.number);
    assert!(!output.is_viewer_behind());
}
