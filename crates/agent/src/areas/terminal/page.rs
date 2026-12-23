use std::{io, pin::pin, sync::Arc, time::Duration};

use homepanel_protocol::{
    StreamMessage,
    areas::terminal::{TerminalControl, TerminalEvent, TerminalSize},
};
use tokio::{
    sync::{Semaphore, mpsc},
    time,
};

use super::{
    output::Next,
    pty::Pty,
    shell::{Connection, Shell},
};
use crate::stream::{StreamChannel, StreamError, StreamReceiver, StreamSender};

/// How much output may be on its way to a page, so that Ctrl+C stays quick.
const MAX_UNSHOWN_BYTES: usize = 512 * 1024;
/// How many messages may wait for a program that does not read its input. The page sends
/// at most 16 KiB in each.
const MAX_WAITING_INPUTS: usize = 512;
/// How long what was typed just before the page left may still take to reach the shell.
const LAST_INPUT_TIME: Duration = Duration::from_secs(1);

/// Connects a page to a shell until the page leaves, the shell ends or another page takes
/// over. `mark_used` must not block.
pub async fn serve(
    shell: Arc<Shell>,
    size: TerminalSize,
    channel: StreamChannel,
    mark_used: impl Fn(),
) -> Result<(), StreamError> {
    let StreamChannel {
        mut sender,
        receiver,
    } = channel;
    let connection = Connection::new(Arc::clone(&shell), size)?;
    let replay_bytes = connection.replay_bytes;
    sender
        .send_json(&TerminalEvent::Attached { replay_bytes })
        .await?;

    let room = Semaphore::new(MAX_UNSHOWN_BYTES);
    tokio::select! {
        result = pass_input(shell.pty(), receiver, &room, mark_used) => result,
        result = pass_output(&connection, sender, &room) => result,
    }
}

async fn pass_input(
    pty: &Pty,
    receiver: StreamReceiver,
    room: &Semaphore,
    mark_used: impl Fn(),
) -> Result<(), StreamError> {
    let (input, waiting_input) = mpsc::channel(MAX_WAITING_INPUTS);
    let mut writing = pin!(write_input(pty, waiting_input));

    let result = tokio::select! {
        result = read_page(pty, receiver, input, room, mark_used) => result,
        result = &mut writing => return result,
    };
    // The program may never read the rest.
    let _ = time::timeout(LAST_INPUT_TIME, writing).await;

    result
}

/// Never waits for the shell. Otherwise a program that does not read its input would hide
/// that the page has shown output or has left.
async fn read_page(
    pty: &Pty,
    mut receiver: StreamReceiver,
    input: mpsc::Sender<Vec<u8>>,
    room: &Semaphore,
    mark_used: impl Fn(),
) -> Result<(), StreamError> {
    loop {
        match receiver.receive().await? {
            // Leaving out a part of a paste could make another command of it, so the
            // stream ends instead.
            StreamMessage::Binary(bytes) => input.try_send(bytes).map_err(|_| {
                io::Error::other("the program in the terminal does not read its input")
            })?,
            StreamMessage::Text(text) => match serde_json::from_str(&text)? {
                TerminalControl::Resize(size) => pty.resize(size)?,
                TerminalControl::Received { bytes } => {
                    let unshown = MAX_UNSHOWN_BYTES.saturating_sub(room.available_permits());
                    room.add_permits(bytes.min(unshown));
                }
                TerminalControl::Used => mark_used(),
            },
        }
    }
}

async fn write_input(
    pty: &Pty,
    mut waiting_input: mpsc::Receiver<Vec<u8>>,
) -> Result<(), StreamError> {
    while let Some(bytes) = waiting_input.recv().await {
        pty.write_all(&bytes).await?;
    }

    Ok(())
}

async fn pass_output(
    connection: &Connection,
    mut sender: StreamSender,
    room: &Semaphore,
) -> Result<(), StreamError> {
    loop {
        match connection.next().await {
            Next::Bytes(bytes) => {
                let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
                sender.send_bytes(bytes).await?;
                tokio::select! {
                    // It is only closed together with this stream.
                    permits = room.acquire_many(length) => if let Ok(permits) = permits {
                        permits.forget();
                    },
                    () = connection.taken() => {}
                }
            }
            Next::Ended => return sender.send_json(&TerminalEvent::Ended).await,
            Next::Taken => return sender.send_json(&TerminalEvent::Taken).await,
            Next::Wait => {}
        }
    }
}
