use std::{collections::VecDeque, sync::Arc, time::Instant};

use tokio::sync::Notify;

/// How much recent output a page gets when it connects again.
const KEPT_BYTES: usize = 256 * 1024;
/// A page this far behind makes the shell wait, so that no output is lost.
const MAX_BEHIND_BYTES: usize = KEPT_BYTES / 2;
const MAX_CHUNK_BYTES: usize = 64 * 1024;
const MAX_CUT_LINE_BYTES: usize = 4 * 1024;

/// The recent output of one shell, and how far the connected page has read it.
pub struct Output {
    bytes: VecDeque<u8>,
    is_cut: bool,
    is_ended: bool,
    viewer: Option<Viewer>,
    viewers_so_far: u64,
    /// Since when no page is connected.
    unwatched_since: Option<Instant>,
}

struct Viewer {
    number: u64,
    /// The position in `bytes` of the next byte to send.
    position: usize,
    wake: Arc<Notify>,
}

pub struct NewViewer {
    pub number: u64,
    pub wake: Arc<Notify>,
    pub replay_bytes: usize,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Next {
    Bytes(Vec<u8>),
    Wait,
    Ended,
    /// Another page has connected.
    Taken,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            bytes: VecDeque::new(),
            is_cut: false,
            is_ended: false,
            viewer: None,
            viewers_so_far: 0,
            unwatched_since: Some(Instant::now()),
        }
    }
}

impl Output {
    pub fn append(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        let excess = self.bytes.len().saturating_sub(KEPT_BYTES);
        if excess > 0 {
            self.bytes.drain(..excess);
            self.is_cut = true;
        }

        if let Some(viewer) = &mut self.viewer {
            viewer.position = viewer.position.saturating_sub(excess);
            viewer.wake.notify_one();
        }
    }

    pub fn end(&mut self) {
        self.is_ended = true;
        if let Some(viewer) = &self.viewer {
            viewer.wake.notify_one();
        }
    }

    pub fn is_viewer_behind(&self) -> bool {
        self.viewer
            .as_ref()
            .is_some_and(|viewer| self.bytes.len() - viewer.position > MAX_BEHIND_BYTES)
    }

    pub fn unwatched_since(&self) -> Option<Instant> {
        self.unwatched_since
    }

    /// The newest page gets the terminal, and an older one is told so.
    pub fn connect(&mut self) -> NewViewer {
        if let Some(previous) = &self.viewer {
            previous.wake.notify_one();
        }

        let position = self.replay_start();
        let wake = Arc::new(Notify::new());
        self.viewers_so_far += 1;
        self.unwatched_since = None;
        self.viewer = Some(Viewer {
            number: self.viewers_so_far,
            position,
            wake: Arc::clone(&wake),
        });

        NewViewer {
            number: self.viewers_so_far,
            wake,
            replay_bytes: self.bytes.len() - position,
        }
    }

    /// Output that lost its start may begin inside a colour code or a letter, so it
    /// starts at the next line.
    fn replay_start(&self) -> usize {
        if !self.is_cut {
            return 0;
        }

        self.bytes
            .iter()
            .take(MAX_CUT_LINE_BYTES)
            .position(|byte| *byte == b'\n')
            .map_or(0, |end| end + 1)
    }

    pub fn disconnect(&mut self, number: u64) {
        if self.is_viewer(number) {
            self.viewer = None;
            self.unwatched_since = Some(Instant::now());
        }
    }

    pub fn is_viewer(&self, number: u64) -> bool {
        self.viewer
            .as_ref()
            .is_some_and(|viewer| viewer.number == number)
    }

    pub fn next(&mut self, number: u64) -> Next {
        let Some(viewer) = self
            .viewer
            .as_mut()
            .filter(|viewer| viewer.number == number)
        else {
            return Next::Taken;
        };

        let chunk: Vec<_> = self
            .bytes
            .range(viewer.position..)
            .take(MAX_CHUNK_BYTES)
            .copied()
            .collect();
        if !chunk.is_empty() {
            viewer.position += chunk.len();
            return Next::Bytes(chunk);
        }
        if self.is_ended {
            return Next::Ended;
        }

        Next::Wait
    }
}
