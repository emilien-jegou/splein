// Responsibility: The decoder handle — a channel read per frame, a command per seek, and the close door.

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Duration;

use riode_media::{DecodedFrame, Decoder, Poll, VideoError, VideoSource};

use super::pipeline::{self, BYTES_PIPELINE, FILE_PIPELINE};

/// What the decoding thread tells the player.
pub(crate) enum Message {
    Frame(DecodedFrame),
    Ended,
    Failed(String),
}

/// What the player tells the decoding thread.
pub(crate) enum Command {
    Seek(Duration),
}

/// A clip decoded by GStreamer.
///
/// The pipeline lives on a thread of its own, so `poll` is a channel read and never blocks a frame.
/// Preroll happens in [`GstDecoder::open`] — the caps and the duration are known at `PAUSED`, and they
/// are what a box lays out with before the first frame arrives — which is why opening a file is the one
/// call here that can take a moment.
pub struct GstDecoder {
    frames: Receiver<Message>,
    /// Dropped to stop the thread: the command channel closing is what ends its loop.
    commands: Option<Sender<Command>>,
    size: (u32, u32),
    duration: Option<Duration>,
    /// Whether the pipeline can be asked to seek. A container fed from memory cannot.
    seekable: bool,
    ended: bool,
    failure: Option<String>,
}

impl GstDecoder {
    /// Opens `source`, or says why it cannot.
    pub fn open(source: &VideoSource) -> Result<Self, VideoError> {
        match source {
            VideoSource::File(_) => Self::start(FILE_PIPELINE, source, true),
            VideoSource::Bytes(_) => Self::start(BYTES_PIPELINE, source, false),
        }
    }

    /// Opens an arbitrary pipeline description — the door a probe takes, because a test source needs no
    /// fixture file and no codec.
    #[cfg(test)]
    pub(crate) fn from_description(description: &str) -> Result<Self, VideoError> {
        Self::start(description, &VideoSource::bytes(Vec::new()), true)
    }

    /// Prerolls the pipeline and hands it to the decoding thread.
    fn start(description: &str, source: &VideoSource, seekable: bool) -> Result<Self, VideoError> {
        let opened = pipeline::preroll(description, source)?;
        let (size, duration) = (opened.size, opened.duration);
        let (outgoing, frames) = pipeline::channels();
        let (commands, incoming) = channel();
        pipeline::spawn(opened, outgoing, incoming)?;
        Ok(Self {
            frames,
            commands: Some(commands),
            size,
            duration,
            seekable,
            ended: false,
            failure: None,
        })
    }
}

impl Decoder for GstDecoder {
    fn poll(&mut self) -> Poll {
        if let Some(failure) = self.failure.clone() {
            return Poll::Failed(VideoError::Failed(failure));
        }
        if self.ended {
            return Poll::Ended;
        }
        match self.frames.try_recv() {
            Ok(Message::Frame(frame)) => Poll::Frame(frame),
            Ok(Message::Ended) => {
                self.ended = true;
                Poll::Ended
            }
            Ok(Message::Failed(reason)) => {
                self.failure = Some(reason.clone());
                Poll::Failed(VideoError::Failed(reason))
            }
            // The thread is gone without saying why: the stream is over as far as the player knows.
            Err(TryRecvError::Disconnected) => {
                self.ended = true;
                Poll::Ended
            }
            Err(TryRecvError::Empty) => Poll::Idle,
        }
    }

    fn seek(&mut self, to: Duration) -> Result<(), VideoError> {
        if !self.seekable {
            // Honest rather than silent: a container fed from memory has no seek index to reopen.
            return Err(VideoError::Unsupported(
                "a video in memory cannot be seeked".to_owned(),
            ));
        }
        let Some(commands) = self.commands.as_ref() else {
            return Err(VideoError::Failed("the decoder stopped".to_owned()));
        };
        commands
            .send(Command::Seek(to))
            .map_err(|_| VideoError::Failed("the decoder stopped".to_owned()))?;
        self.ended = false;
        // The frames already queued belong to where the playhead used to be.
        while self.frames.try_recv().is_ok() {}
        Ok(())
    }

    fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn close(&mut self) {
        self.commands = None;
    }
}

impl Drop for GstDecoder {
    fn drop(&mut self) {
        // Dropping the sender ends the thread's loop, which sets the pipeline to `NULL`.
        self.commands = None;
    }
}
