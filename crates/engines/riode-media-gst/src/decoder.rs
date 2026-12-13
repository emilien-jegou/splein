// Responsibility: The decoder handle — a channel read per frame, a command per seek, and the close door.

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use riode_media::{DecodedFrame, Decoder, Poll, Sound, VideoError, VideoSource};

use super::graph;
use super::thread;

/// What the decoding thread tells the player.
pub(crate) enum Message {
    Frame(DecodedFrame),
    Ended,
    Failed(String),
}

/// What the player tells the decoding thread.
pub(crate) enum Command {
    Seek(Duration),
    /// Suspend or resume the whole pipeline, so the sound stops with the picture.
    Pause(bool),
    /// Set the gain and the mute on the branch's one element.
    Sound(Sound),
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
    /// The same pipeline the thread drives — a refcount, not a second pipeline. It is here so the
    /// clock can be read on the frame's own thread without a round trip through the player's channel.
    pipeline: gst::Pipeline,
    size: (u32, u32),
    duration: Option<Duration>,
    /// Whether the pipeline can be asked to seek. A container fed from memory cannot.
    seekable: bool,
    /// Whether an audio sink took a stream: with none, there is no clock to offer.
    has_audio: bool,
    ended: bool,
    failure: Option<String>,
}

impl GstDecoder {
    /// Opens `source`, or says why it cannot.
    pub fn open(source: &VideoSource) -> Result<Self, VideoError> {
        let seekable = matches!(source, VideoSource::File(_));
        Self::from_opened(graph::open(source)?, seekable)
    }

    /// Opens an arbitrary pipeline description — the door a probe takes, because a test source needs no
    /// fixture file and no codec.
    /// Hands a prerolled graph to the decoding thread.
    fn from_opened(opened: graph::Opened, seekable: bool) -> Result<Self, VideoError> {
        let (size, duration, has_audio) = (opened.size, opened.duration, opened.has_audio);
        let pipeline = opened.pipeline.clone();
        let (outgoing, frames) = thread::channels();
        let (commands, incoming) = channel();
        thread::spawn(opened, outgoing, incoming)?;
        Ok(Self {
            frames,
            commands: Some(commands),
            pipeline,
            size,
            duration,
            seekable,
            has_audio,
            ended: false,
            failure: None,
        })
    }

    /// The pipeline's current state.
    ///
    /// Only a probe needs this: whether a pause reached the pipeline is the one thing about it that
    /// cannot be read from the clock, because a sink freezes its clock on its own schedule.
    #[cfg(test)]
    pub(crate) fn state(&self) -> gst::State {
        self.pipeline.current_state()
    }

    /// Sends `command`, and treats a closed channel as "the thread is already gone".
    fn send(&self, command: Command) {
        if let Some(commands) = self.commands.as_ref() {
            if commands.send(command).is_err() {
                tracing::debug!(target: "riode::media", "the decoder thread is gone");
            }
        }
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

    fn set_playing(&mut self, playing: bool) {
        self.send(Command::Pause(!playing));
    }

    fn set_sound(&mut self, sound: Sound) {
        self.send(Command::Sound(sound));
    }

    fn clock(&self) -> Option<Duration> {
        // A branch that took no stream has no position to give. Whether a *silenced* sink may still
        // drive the picture is the player's rule, not this crate's: here it is only "where is it now".
        if !self.has_audio {
            return None;
        }
        self.pipeline
            .query_position::<gst::ClockTime>()
            .map(|at| Duration::from_nanos(at.nseconds()))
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
