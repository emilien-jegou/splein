// Responsibility: Proves the GStreamer decoder — frames arrive, timestamps advance, a seek lands.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gstreamer as gst;
use riode_media::{Decoder, Poll, VideoError, VideoSource};

use super::GstDecoder;

/// Pulls until a frame arrives or the budget of polls runs out.
fn pull(decoder: &mut GstDecoder) -> Option<(Duration, (u32, u32))> {
    for _ in 0..600 {
        match decoder.poll() {
            Poll::Frame(frame) => return Some((frame.pts, (frame.image.width, frame.image.height))),
            Poll::Idle => std::thread::sleep(Duration::from_millis(5)),
            Poll::Ended | Poll::Failed(_) => return None,
        }
    }
    None
}

#[test]
fn frames_arrive_with_advancing_timestamps() {
    let path = fixture();
    let mut decoder = GstDecoder::open(&VideoSource::file(&path)).expect("the fixture opens");
    assert_eq!(decoder.size(), (320, 240), "the size is known before the first frame");

    let mut seen = Vec::new();
    while let Some((pts, size)) = pull(&mut decoder) {
        assert_eq!(size, (320, 240), "every frame is the negotiated size");
        seen.push(pts);
    }

    drop(std::fs::remove_file(Path::new(&path)));
    assert_eq!(seen.len(), 4, "every buffer the file was written with arrives");
    assert!(
        seen.windows(2).all(|pair| pair[0] <= pair[1]),
        "timestamps never go backwards: {seen:?}"
    );
}

#[test]
fn the_end_of_a_finite_stream_is_reported_once() {
    let path = fixture();
    let mut decoder = GstDecoder::open(&VideoSource::file(&path)).expect("the fixture opens");
    while pull(&mut decoder).is_some() {}
    drop(std::fs::remove_file(Path::new(&path)));

    // Once the end has been seen it stays seen: a player that asked again must not be told the
    // stream restarted.
    assert!(matches!(decoder.poll(), Poll::Ended));
    assert!(matches!(decoder.poll(), Poll::Ended));
}

#[test]
fn something_that_is_not_a_clip_is_a_reason_not_a_panic() {
    let path = std::env::temp_dir().join(format!("riode-media-junk-{}.webm", std::process::id()));
    std::fs::write(&path, b"not a container at all").expect("the junk file is written");

    let error = GstDecoder::open(&VideoSource::file(&path))
        .err()
        .expect("bytes that typefind cannot place do not open");
    drop(std::fs::remove_file(Path::new(&path)));

    assert!(!error.message().is_empty());
}

#[test]
fn a_missing_file_is_a_reason_not_a_panic() {
    let error = GstDecoder::open(&VideoSource::file("/nonexistent/clip.webm"))
        .err()
        .expect("a file that is not there cannot be decoded");

    assert!(!error.message().is_empty());
}

/// Writes a four-frame WebM with `gst-launch`, so the file and memory paths are tested against a real
/// container rather than against a mock of one.
fn fixture() -> PathBuf {
    // One file per call: the tests run in parallel, and a shared name means one deletes the fixture
    // another is still reading.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "riode-media-{}-{serial}.webm",
        std::process::id()
    ));
    let status = std::process::Command::new("gst-launch-1.0")
        .args([
            "-q",
            "videotestsrc",
            "num-buffers=4",
            "!",
            "vp8enc",
            "!",
            "webmmux",
            "!",
            "filesink",
        ])
        .arg(format!("location={}", path.display()))
        .status()
        .expect("gst-launch writes the fixture");
    assert!(status.success(), "the fixture encodes");
    assert!(path.exists() && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0));
    path
}

/// Every frame of a decoder that has to finish, so a test can count them.
fn drain(decoder: &mut GstDecoder) -> Vec<(Duration, (u32, u32))> {
    let mut seen = Vec::new();
    while let Some(frame) = pull(decoder) {
        seen.push(frame);
    }
    seen
}

#[test]
fn a_container_on_disk_plays_through_filesrc() {
    let path = fixture();
    let mut decoder = GstDecoder::open(&VideoSource::file(&path)).expect("the fixture opens");
    assert_eq!(decoder.size(), (320, 240));
    assert!(decoder.duration().is_some(), "a container states its length");

    let seen = drain(&mut decoder);
    drop(std::fs::remove_file(Path::new(&path)));

    assert_eq!(seen.len(), 4, "four buffers in, four frames out");
}

#[test]
fn the_same_bytes_fed_from_memory_play_too() {
    let path = fixture();
    let bytes = std::fs::read(&path).expect("the fixture reads back");
    drop(std::fs::remove_file(Path::new(&path)));

    let mut decoder =
        GstDecoder::open(&VideoSource::bytes(bytes)).expect("a container in memory opens");

    // The container is pushed before the pipeline is waited on, so even a memory source answers
    // before its first frame: the size is negotiated, not discovered.
    assert_eq!(decoder.size(), (320, 240), "a memory source knows its caps");
    assert!(decoder.duration().is_some(), "and states its length");

    let seen = drain(&mut decoder);

    assert_eq!(seen.len(), 4, "a memory source decodes the same clip");
}

#[test]
fn a_memory_source_refuses_to_seek_and_says_why() {
    let path = fixture();
    let bytes = std::fs::read(&path).expect("the fixture reads back");
    drop(std::fs::remove_file(Path::new(&path)));
    let mut decoder =
        GstDecoder::open(&VideoSource::bytes(bytes)).expect("a container in memory opens");

    // A container fed from memory has no seek index to reopen, and the answer is a reason rather
    // than silence.
    match decoder.seek(Duration::from_secs(1)) {
        Err(VideoError::Unsupported(reason)) => assert!(reason.contains("memory")),
        Ok(()) => panic!("a memory source cannot seek, so this must not succeed"),
        Err(other) => panic!("unexpected refusal: {other}"),
    }
}

/// Writes a short WebM with a picture *and* a sine tone, which is the only shape that can prove the
/// sound drives the clock: a file with no audio leaves the branch dangling by design.
fn tone_fixture() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "riode-media-tone-{}-{serial}.webm",
        std::process::id()
    ));
    let status = std::process::Command::new("gst-launch-1.0")
        .args([
            "-q",
            "videotestsrc",
            "num-buffers=25",
            "!",
            "vp8enc",
            "!",
            "webmmux",
            "name=m",
            "!",
            "filesink",
        ])
        .arg(format!("location={}", path.display()))
        .args([
            "audiotestsrc",
            "num-buffers=50",
            "wave=sine",
            "!",
            "opusenc",
            "!",
            "m.",
        ])
        .status()
        .expect("gst-launch writes the tone fixture");
    assert!(status.success(), "the tone fixture encodes");
    assert!(path.exists() && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0));
    path
}

/// Waits for the pipeline to reach `wanted`, pulling frames the way a player does.
///
/// The pulling is not incidental: a sink that nobody reads cannot preroll, so a probe that waited
/// with its hands still would report a pause it can never leave.
fn settles_to(decoder: &mut GstDecoder, wanted: gst::State) -> bool {
    for _ in 0..300 {
        if decoder.state() == wanted {
            return true;
        }
        let _ = decoder.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Waits for the sink's clock to pass `after`, or gives up after a second and a half.
fn wait_for_clock(decoder: &GstDecoder, after: Duration) -> Option<Duration> {
    let mut seen = None;
    for _ in 0..300 {
        seen = decoder.clock();
        if seen.is_some_and(|at| at > after) {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    seen
}

#[test]
fn a_clip_with_sound_offers_the_sink_as_its_clock() {
    let path = tone_fixture();
    let mut decoder = GstDecoder::open(&VideoSource::file(&path)).expect("the fixture opens");

    // The picture is still negotiated: the audio branch is beside it, not instead of it.
    assert_eq!(decoder.size(), (320, 240), "the caps state the frame size");

    let first = wait_for_clock(&decoder, Duration::from_millis(40))
        .expect("an audible clip offers a clock");
    let later = wait_for_clock(&decoder, first + Duration::from_millis(100))
        .expect("the clock keeps running");
    assert!(
        later > first,
        "the sink moves on its own: {first:?} then {later:?}"
    );

    // A pause reaches the pipeline itself, which is what stops the sound with the picture: the clock
    // is then frozen by the sink on its own schedule, so the state is what a probe can name.
    decoder.set_playing(false);
    assert!(
        settles_to(&mut decoder, gst::State::Paused),
        "a paused clip pauses its pipeline"
    );

    decoder.set_playing(true);
    assert!(
        settles_to(&mut decoder, gst::State::Playing),
        "and playing again resumes it"
    );

    drop(std::fs::remove_file(&path));
}

#[test]
fn a_clip_with_no_sound_offers_no_clock() {
    let path = fixture();
    let decoder = GstDecoder::open(&VideoSource::file(&path)).expect("the fixture opens");

    // The branch took no stream, so there is nothing to drive the picture with and the player keeps
    // its own frame clock. Opening is still a success, which is the whole point.
    assert_eq!(decoder.clock(), None);
    drop(std::fs::remove_file(Path::new(&path)));
}
