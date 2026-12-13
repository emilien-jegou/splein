// Responsibility: The graph — the two ways a clip is prerolled, and what a preroll tells the player.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use riode_media::{VideoError, VideoSource};

use super::pipeline::frame_size;

/// The element frames are pulled from. Named, because the graph owns it once it is built.
const SINK: &str = "sink";

/// The video sink a `playbin` is given: convert once to the scene's format, then hand frames over.
///
/// `sync=false drop=true` is deliberate. The player decides which frame is due and against which
/// clock, so a sink that also synced would be a second opinion about the same instant — and the
/// player's opinion is the one an audio clock is allowed to correct.
const VIDEO_SINK: &str = "videoconvert ! video/x-raw,format=RGBA ! \
     appsink name=sink max-buffers=4 sync=false drop=true";

/// What a clip whose audio device cannot be opened falls back to: the branch still prerolls, silently.
const SILENT_SINK: &str = "fakesink";

/// A container in memory, decoded by hand.
///
/// `playbin` is the graph for a file and not for this one: its `source` property is read-only, so a
/// buffer in memory cannot be handed to it. The wire here has no audio branch, which is why a clip in
/// memory plays silent — a branch with no stream on it never prerolls, and a graph that waits on one
/// would never start at all.
const MEMORY_GRAPH: &str = "appsrc name=src is-live=false block=true stream-type=stream ! decodebin ! \
     videoconvert ! video/x-raw,format=RGBA ! \
     appsink name=sink max-buffers=4 sync=false drop=true";

/// A pipeline built and prerolled, with what its caps and its container already state.
pub(crate) struct Opened {
    pub(crate) pipeline: gst::Pipeline,
    pub(crate) sink: AppSink,
    pub(crate) size: (u32, u32),
    pub(crate) duration: Option<Duration>,
    /// Whether a sound is actually playing, which is what lets it drive the clock.
    pub(crate) has_audio: bool,
}

/// Opens `source`.
///
/// A file goes through `playbin`, which builds one branch per stream the container carries: a
/// video-only clip never waits on an audio sink, and a clip with sound is driven by the audio sink's
/// clock because that is the clock GStreamer hands the pipeline. A machine with no working audio
/// device cannot open that branch at all, so a file is tried once more without it — a picture is
/// worth more than the sound it came with.
pub(crate) fn open(source: &VideoSource) -> Result<Opened, VideoError> {
    match source {
        VideoSource::File(path) => match via_playbin(path, true) {
            Ok(opened) => Ok(opened),
            Err(audible) => via_playbin(path, false).map_err(|_| audible),
        },
        VideoSource::Bytes(bytes) => via_memory(bytes),
    }
}

/// A clip on disk, audible or silent, through `playbin`.
fn via_playbin(path: &Path, audio: bool) -> Result<Opened, VideoError> {
    init();
    let pipeline = gst::ElementFactory::make("playbin")
        .build()
        .map_err(|error| VideoError::Unsupported(format!("playbin could not be made: {error}")))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| VideoError::Unsupported("playbin is not a pipeline".to_owned()))?;
    let video_sink = gst::parse::bin_from_description(VIDEO_SINK, true).map_err(|error| {
        VideoError::Unsupported(format!("the video sink could not be built: {error}"))
    })?;
    pipeline.set_property("video-sink", &video_sink);
    if !audio {
        let silent = gst::ElementFactory::make(SILENT_SINK).build().map_err(|error| {
            VideoError::Unsupported(format!("the silent sink could not be made: {error}"))
        })?;
        pipeline.set_property("audio-sink", silent);
    }
    pipeline.set_property("uri", file_uri(path));
    start(&pipeline)?;
    settle(pipeline, audio)
}

/// The `file://` address of `path`, with everything a URL cannot carry escaped.
///
/// Hand-rolled because this crate has no URI helper and playbin wants an address, not a path: a `?`,
/// a `#`, a `%` or a space in a file name would otherwise be read as URL syntax.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(byte));
            }
            other => uri.push_str(&format!("%{other:02X}")),
        }
    }
    uri
}

/// A container already in memory.
fn via_memory(bytes: &Arc<Vec<u8>>) -> Result<Opened, VideoError> {
    init();
    let element = gst::parse::launch(MEMORY_GRAPH).map_err(|error| {
        VideoError::Unsupported(format!("the pipeline could not be built: {error}"))
    })?;
    let pipeline = element
        .downcast::<gst::Pipeline>()
        .map_err(|_| VideoError::Unsupported("the pipeline is not a pipeline".to_owned()))?;
    // `set_state` answers as soon as the transition is pending, which is what leaves room to hand the
    // source its bytes: a graph waiting for data it has not been given would never preroll.
    start(&pipeline)?;
    let Some(source) = pipeline.by_name("src").and_then(|src| src.downcast::<gstreamer_app::AppSrc>().ok())
    else {
        return Err(VideoError::Unsupported("the pipeline has no appsrc".to_owned()));
    };
    source
        .push_buffer(gst::Buffer::from_mut_slice(bytes.as_ref().to_vec()))
        .map_err(|error| {
            VideoError::Unsupported(format!("the container could not be handed over: {error}"))
        })?;
    if let Err(error) = source.end_of_stream() {
        tracing::debug!(target: "riode::media", %error, "the stream end could not be signalled");
    }
    settle(pipeline, false)
}

/// Stops `pipeline` at `PAUSED` and reads what that state already knows.
///
/// `PAUSED` is the whole reason this is its own call: the caps are negotiated there, so a box knows
/// the frame size before the first frame arrives, and the duration is queryable — which is what a
/// scrubber needs to draw before anything plays.
fn settle(pipeline: gst::Pipeline, audible: bool) -> Result<Opened, VideoError> {
    if let (Err(error), _, _) = pipeline.state(gst::ClockTime::from_seconds(5)) {
        if let Err(error) = pipeline.set_state(gst::State::Null) {
            tracing::debug!(target: "riode::media", %error, "the pipeline would not stop");
        }
        return Err(VideoError::Unsupported(format!(
            "the source could not be opened: {error}"
        )));
    }
    let sink = pipeline
        .by_name(SINK)
        .and_then(|sink| sink.downcast::<AppSink>().ok())
        .ok_or_else(|| VideoError::Unsupported("the pipeline has no appsink".to_owned()))?;
    let size = sink
        .static_pad("sink")
        .and_then(|pad| pad.current_caps())
        .and_then(|caps| frame_size(&caps))
        .unwrap_or((0, 0));
    let duration = pipeline
        .query_duration::<gst::ClockTime>()
        .map(|total| Duration::from_nanos(total.nseconds()));
    // Asked of the graph, not of the sink: only the element that owns the branches knows whether the
    // container carried a sound, and a silent fallback is not a sound even when it did.
    let has_audio = audible
        && pipeline.find_property("n-audio").is_some()
        && pipeline.property::<i32>("n-audio") > 0;
    Ok(Opened {
        pipeline,
        sink,
        size,
        duration,
        has_audio,
    })
}

/// Starts `pipeline` towards `PAUSED`, which returns while the transition is still pending.
fn start(pipeline: &gst::Pipeline) -> Result<(), VideoError> {
    pipeline
        .set_state(gst::State::Paused)
        .map(|_| ())
        .map_err(|error| VideoError::Unsupported(format!("the pipeline refused to start: {error}")))
}

/// Starts GStreamer once per process, and reports a failure to start as the reason no clip plays.
pub(crate) fn init() {
    static START: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    START.get_or_init(|| {
        if let Err(error) = gst::init() {
            tracing::error!(target: "riode::media", %error, "gstreamer could not start");
        }
    });
}
