// Responsibility: The GStreamer side — preroll, the decoding thread, and a frame out of a sample.

use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use riode_core::scene::image::ImageSource;
use riode_media::{DecodedFrame, VideoError, VideoSource};

use super::decoder::{Command, Message};

/// How many frames the pipeline may run ahead of the player before it is throttled.
///
/// Small on purpose: the player drops what it cannot show on time, so a deep queue would only spend
/// memory on frames that are already late when they are read.
pub(crate) const DEPTH: usize = 4;

/// How long the thread waits for the next sample before looking at its command channel again.
const PULL_MS: u64 = 20;

/// The pipeline a file plays through: decode, convert once to the scene's format, one sink.
pub(crate) const FILE_PIPELINE: &str =
    "filesrc name=src ! decodebin ! videoconvert ! video/x-raw,format=RGBA ! \
     appsink name=sink max-buffers=4 sync=false drop=true";

/// The same for a container already in memory. `decodebin` typefinds, so the format is not stated.
pub(crate) const BYTES_PIPELINE: &str =
    "appsrc name=src is-live=false block=true stream-type=stream ! decodebin ! videoconvert ! \
     video/x-raw,format=RGBA ! appsink name=sink max-buffers=4 sync=false drop=true";

/// A pipeline built and prerolled, with what its caps and its container already state.
pub(crate) struct Opened {
    pub(crate) pipeline: gst::Pipeline,
    pub(crate) sink: AppSink,
    pub(crate) size: (u32, u32),
    pub(crate) duration: Option<Duration>,
    /// The container to push, for a source that came from memory.
    pub(crate) bytes: Option<Arc<Vec<u8>>>,
}

/// Builds `description`, points it at `source`, and stops it at `PAUSED`.
///
/// `PAUSED` is the whole reason this exists as its own call: the caps are negotiated there, so a box
/// knows the frame size before the first frame arrives, and the duration is queryable — which is what
/// a scrubber needs to draw before anything plays.
pub(crate) fn preroll(description: &str, source: &VideoSource) -> Result<Opened, VideoError> {
    start_map();
    let element = gst::parse::launch(description)
        .map_err(|error| VideoError::Unsupported(format!("the pipeline could not be built: {error}")))?;
    let pipeline = element
        .downcast::<gst::Pipeline>()
        .map_err(|_| VideoError::Unsupported("the pipeline is not a pipeline".to_owned()))?;
    let sink = pipeline
        .by_name("sink")
        .and_then(|sink| sink.downcast::<AppSink>().ok())
        .ok_or_else(|| VideoError::Unsupported("the pipeline has no appsink".to_owned()))?;
    let bytes = match source {
        VideoSource::File(path) => {
            let filesrc = pipeline
                .by_name("src")
                .ok_or_else(|| VideoError::Unsupported("the pipeline has no filesrc".to_owned()))?;
            filesrc.set_property("location", path.to_string_lossy().as_ref());
            None
        }
        VideoSource::Bytes(bytes) => Some(Arc::clone(bytes)),
    };
    pipeline.set_state(gst::State::Paused).map_err(|error| {
        VideoError::Unsupported(format!("the pipeline refused to start: {error}"))
    })?;
    if let (Err(error), _, _) = pipeline.state(gst::ClockTime::from_seconds(5)) {
        if let Err(error) = pipeline.set_state(gst::State::Null) {
            tracing::debug!(target: "riode::media", %error, "the pipeline would not stop");
        }
        return Err(VideoError::Unsupported(format!(
            "the source could not be opened: {error}"
        )));
    }
    let size = sink
        .static_pad("sink")
        .and_then(|pad| pad.current_caps())
        .and_then(|caps| frame_size(&caps))
        .unwrap_or((0, 0));
    let duration = pipeline
        .query_duration::<gst::ClockTime>()
        .map(|total| Duration::from_nanos(total.nseconds()));
    Ok(Opened {
        pipeline,
        sink,
        size,
        duration,
        bytes,
    })
}

/// Hands `opened` to a thread that plays it and pushes frames back.
pub(crate) fn spawn(
    opened: Opened,
    frames: SyncSender<Message>,
    commands: Receiver<Command>,
) -> Result<(), VideoError> {
    let Opened {
        pipeline,
        sink,
        bytes,
        ..
    } = opened;
    std::thread::Builder::new()
        .name("riode-video".to_owned())
        .spawn(move || run(pipeline, sink, bytes, frames, commands))
        .map(|_| ())
        .map_err(|error| {
            VideoError::Unsupported(format!("the decoder thread could not start: {error}"))
        })
}

/// The decoding thread: play, feed a memory source, then pull samples until the player is gone.
fn run(
    pipeline: gst::Pipeline,
    sink: AppSink,
    bytes: Option<Arc<Vec<u8>>>,
    frames: SyncSender<Message>,
    commands: Receiver<Command>,
) {
    if let Err(error) = pipeline.set_state(gst::State::Playing) {
        drop(frames.send(Message::Failed(format!("playback could not start: {error}"))));
        return;
    }
    if let Some(bytes) = bytes {
        feed(&pipeline, &bytes);
    }
    let mut announced_end = false;
    loop {
        match commands.try_recv() {
            Ok(Command::Seek(to)) => {
                if pipeline
                    .seek_simple(
                        gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT,
                        gst::ClockTime::from_nseconds(u64::try_from(to.as_nanos()).unwrap_or(u64::MAX)),
                    )
                    .is_ok()
                {
                    announced_end = false;
                }
            }
            Err(TryRecvError::Empty) => {}
            // The player is gone: release the device and end.
            Err(TryRecvError::Disconnected) => break,
        }
        match sink.try_pull_sample(gst::ClockTime::from_mseconds(PULL_MS)) {
            Some(sample) => {
                if let Some(frame) = frame_of(&sample) {
                    if frames.send(Message::Frame(frame)).is_err() {
                        break;
                    }
                }
            }
            None => {
                if sink.is_eos() && !announced_end {
                    announced_end = true;
                    if frames.send(Message::Ended).is_err() {
                        break;
                    }
                }
            }
        }
    }
    if let Err(error) = pipeline.set_state(gst::State::Null) {
        tracing::debug!(target: "riode::media", %error, "the pipeline would not stop");
    }
}

/// Pushes a whole container into `appsrc` and closes the stream.
fn feed(pipeline: &gst::Pipeline, bytes: &[u8]) {
    let Some(source) = pipeline.by_name("src") else {
        return;
    };
    let Some(source) = source.downcast_ref::<gstreamer_app::AppSrc>() else {
        return;
    };
    if let Err(error) = source.push_buffer(gst::Buffer::from_mut_slice(bytes.to_vec())) {
        tracing::warn!(target: "riode::media", %error, "the container could not be handed over");
        return;
    }
    if let Err(error) = source.end_of_stream() {
        tracing::debug!(target: "riode::media", %error, "the stream end could not be signalled");
    }
}

/// The frame size the negotiated caps state.
fn frame_size(caps: &gst::CapsRef) -> Option<(u32, u32)> {
    let structure = caps.structure(0)?;
    let width = u32::try_from(structure.get::<i32>("width").ok()?).ok()?;
    let height = u32::try_from(structure.get::<i32>("height").ok()?).ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// One sample as a frame, or `None` when it is not a frame this crate can hand on.
fn frame_of(sample: &gst::Sample) -> Option<DecodedFrame> {
    let buffer = sample.buffer()?;
    let pts = buffer
        .pts()
        .map(|at| Duration::from_nanos(at.nseconds()))
        .unwrap_or_default();
    let (width, height) = frame_size(sample.caps()?)?;
    let map = buffer.map_readable().ok()?;
    let pixels = pack(map.as_slice(), width, height)?;
    Some(DecodedFrame {
        image: ImageSource::from_straight_rgba8(width, height, pixels),
        pts,
    })
}

/// Rows out of a buffer that may carry stride padding.
///
/// `videoconvert` emits tightly packed frames, so the fast path is a copy of the whole buffer; a padded
/// buffer is read row by row rather than refused, because the stride is the buffer's business and not
/// a reason to lose a frame.
fn pack(data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let row = usize::try_from(width).ok()? * 4;
    let rows = usize::try_from(height).ok()?;
    if row == 0 || rows == 0 {
        return None;
    }
    let stride = data.len() / rows;
    if stride < row {
        return None;
    }
    if stride == row {
        return Some(data.to_vec());
    }
    let mut out = Vec::with_capacity(row * rows);
    for line in 0..rows {
        let start = line * stride;
        out.extend_from_slice(data.get(start..start + row)?);
    }
    Some(out)
}

/// Starts GStreamer once per process, and reports a failure to start as the reason no clip plays.
fn start_map() {
    static START: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    START.get_or_init(|| {
        if let Err(error) = gst::init() {
            tracing::error!(target: "riode::media", %error, "gstreamer could not start");
        }
    });
}

/// The channel pair the thread and the handle share, made here so `DEPTH` has one home.
pub(crate) fn channels() -> (SyncSender<Message>, Receiver<Message>) {
    sync_channel(DEPTH)
}
