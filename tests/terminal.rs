#![allow(clippy::unwrap_used)]

use std::{fs::OpenOptions, future, process::Stdio, sync::Arc, time::Duration};

use homepanel_agent::areas::terminal::{
    output::{Next, Output},
    pty::Pty,
    shell::{Connection, Shell},
};
use homepanel_protocol::areas::terminal::TerminalSize;
use tokio::{process::Command, task::JoinHandle, time};

const SIZE: TerminalSize = TerminalSize {
    columns: 80,
    rows: 24,
};
const KEPT_BYTES: usize = 256 * 1024;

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
