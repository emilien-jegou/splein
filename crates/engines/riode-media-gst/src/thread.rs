// Responsibility: The decoding thread — the commands the player sends it, and the samples it pulls back.

use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use riode_media::{Sound, VideoError};

use super::decoder::{Command, Message};
use super::graph::Opened;
use super::pipeline::frame_of;

/// How many frames the pipeline may run ahead of the player before it is throttled.
///
/// Small on purpose: the player drops what it cannot show on time, so a deep queue would only spend
/// memory on frames that are already late when they are read.
pub(crate) const DEPTH: usize = 4;

/// How long the thread waits for the next sample before looking at its command channel again.
///
/// Shared with the pausing path: a paused pipeline produces nothing, and this is what keeps the thread
/// from parking on a sample that will not come until the player says `play`.
const PULL_MS: u64 = 20;

/// The channel pair the thread and the handle share, made here so `DEPTH` has one home.
pub(crate) fn channels() -> (SyncSender<Message>, Receiver<Message>) {
    sync_channel(DEPTH)
}

/// Hands `opened` to a thread that plays it and pushes frames back.
pub(crate) fn spawn(
    opened: Opened,
    frames: SyncSender<Message>,
    commands: Receiver<Command>,
) -> Result<(), VideoError> {
    let Opened { pipeline, sink, .. } = opened;
    std::thread::Builder::new()
        .name("riode-video".to_owned())
        .spawn(move || run(pipeline, sink, frames, commands))
        .map(|_| ())
        .map_err(|error| {
            VideoError::Unsupported(format!("the decoder thread could not start: {error}"))
        })
}

/// The decoding thread: play, then pull samples until the player is gone.
fn run(
    pipeline: gst::Pipeline,
    sink: AppSink,
    frames: SyncSender<Message>,
    commands: Receiver<Command>,
) {
    if let Err(error) = pipeline.set_state(gst::State::Playing) {
        drop(frames.send(Message::Failed(format!(
            "playback could not start: {error}"
        ))));
        return;
    }
    let mut announced_end = false;
    loop {
        if !poll_command(&pipeline, &commands, &mut announced_end) {
            break;
        }
        if !pull_frame(&sink, &frames, &mut announced_end) {
            break;
        }
    }
    if let Err(error) = pipeline.set_state(gst::State::Null) {
        tracing::debug!(target: "riode::media", %error, "the pipeline would not stop");
    }
}

fn poll_command(
    pipeline: &gst::Pipeline,
    commands: &Receiver<Command>,
    announced_end: &mut bool,
) -> bool {
    match commands.try_recv() {
        Ok(Command::Seek(to)) => {
            if pipeline
                .seek_simple(
                    gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT,
                    gst::ClockTime::from_nseconds(u64::try_from(to.as_nanos()).unwrap_or(u64::MAX)),
                )
                .is_ok()
            {
                *announced_end = false;
            }
        }
        // The sound and the picture stop together, or a paused clip keeps talking.
        Ok(Command::Pause(paused)) => {
            let state = if paused {
                gst::State::Paused
            } else {
                gst::State::Playing
            };
            if let Err(error) = pipeline.set_state(state) {
                tracing::warn!(target: "riode::media", %error, "the pipeline refused to change state");
            }
        }
        Ok(Command::Sound(sound)) => apply_sound(pipeline, sound),
        Err(TryRecvError::Empty) => {}
        // The player is gone: release the device and end.
        Err(TryRecvError::Disconnected) => return false,
    }
    true
}

fn pull_frame(sink: &AppSink, frames: &SyncSender<Message>, announced_end: &mut bool) -> bool {
    match sink.try_pull_sample(gst::ClockTime::from_mseconds(PULL_MS)) {
        Some(sample) => {
            if let Some(frame) = frame_of(&sample) {
                return frames.send(Message::Frame(frame)).is_ok();
            }
        }
        None => {
            if sink.is_eos() && !*announced_end {
                *announced_end = true;
                return frames.send(Message::Ended).is_ok();
            }
        }
    }
    true
}

/// Sets the gain and the mute.
///
/// `playbin` implements `GstStreamVolume` itself, so this is two properties on the one element that
/// already knows which branch the sound is on. A graph with no such properties has no sound to turn
/// down — a container fed from memory — and asking it for one would be a panic, not a default.
fn apply_sound(pipeline: &gst::Pipeline, sound: Sound) {
    if pipeline.find_property("volume").is_none() {
        return;
    }
    pipeline.set_property("volume", f64::from(sound.volume));
    pipeline.set_property("mute", sound.muted);
}
