use homepanel_protocol::{FrameError, StreamMessage, read_frame, write_frame};
use serde::Serialize;
use tokio::net::{
    UnixStream,
    unix::{OwnedReadHalf, OwnedWriteHalf},
};

pub type StreamError = FrameError;

/// The browser's end of an open stream.
pub struct StreamChannel {
    pub sender: StreamSender,
    pub receiver: StreamReceiver,
}

pub struct StreamSender(OwnedWriteHalf);

pub struct StreamReceiver(OwnedReadHalf);

impl StreamChannel {
    pub fn new(stream: UnixStream) -> Self {
        let (reader, writer) = stream.into_split();

        Self {
            sender: StreamSender(writer),
            receiver: StreamReceiver(reader),
        }
    }
}

impl StreamSender {
    pub async fn send_json(&mut self, value: &impl Serialize) -> Result<(), StreamError> {
        let text = serde_json::to_string(value)?;

        write_frame(&mut self.0, &StreamMessage::Text(text)).await
    }

    pub async fn send_bytes(&mut self, bytes: Vec<u8>) -> Result<(), StreamError> {
        write_frame(&mut self.0, &StreamMessage::Binary(bytes)).await
    }
}

impl StreamReceiver {
    /// Waits for the next message. An error means that the browser has gone. Must not
    /// be cancelled halfway: give it a task of its own instead of a `select!` branch.
    pub async fn receive(&mut self) -> Result<StreamMessage, StreamError> {
        read_frame(&mut self.0).await
    }

    /// Waits until the browser has gone. A stream that can be quiet must watch this, or
    /// its work and its connection stay until the next message: put it in a `select!`
    /// beside the sending loop.
    pub async fn closed(mut self) {
        while self.receive().await.is_ok() {}
    }
}
