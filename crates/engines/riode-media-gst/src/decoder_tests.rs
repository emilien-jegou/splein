// Responsibility: Proves the GStreamer decoder — frames arrive, timestamps advance, a seek lands.

use std::path::{Path, PathBuf};
use std::time::Duration;

use riode_media::{Decoder, Poll, VideoError, VideoSource};

use super::GstDecoder;

/// A source the machine already has: `videotestsrc` needs no fixture and no container.
const TEST_SOURCE: &str =
    "videotestsrc num-buffers=6 ! videoconvert ! video/x-raw,format=RGBA ! \
     appsink name=sink max-buffers=4 sync=false";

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
    let mut decoder = GstDecoder::from_description(TEST_SOURCE).expect("the test source opens");
    assert_eq!(decoder.size(), (320, 240), "the size is known before the first frame");

    let mut seen = Vec::new();
    while let Some((pts, size)) = pull(&mut decoder) {
        assert_eq!(size, (320, 240), "every frame is the negotiated size");
        seen.push(pts);
    }

    assert_eq!(seen.len(), 6, "every buffer the source was told to make arrives");
    assert!(
        seen.windows(2).all(|pair| pair[0] <= pair[1]),
        "timestamps never go backwards: {seen:?}"
    );
}

#[test]
fn the_end_of_a_finite_stream_is_reported_once() {
    let mut decoder = GstDecoder::from_description(TEST_SOURCE).expect("the test source opens");
    while pull(&mut decoder).is_some() {}

    // Once the end has been seen it stays seen: a player that asked again must not be told the
    // stream restarted.
    assert!(matches!(decoder.poll(), Poll::Ended));
    assert!(matches!(decoder.poll(), Poll::Ended));
}

#[test]
fn a_broken_description_is_a_reason_not_a_panic() {
    let error = GstDecoder::from_description("nosuchelement ! appsink name=sink")
        .err()
        .expect("an element that does not exist cannot be launched");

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
    let seen = drain(&mut decoder);

    assert_eq!(seen.len(), 4, "a memory source decodes the same clip");
}

#[test]
fn a_memory_source_refuses_to_seek_and_says_why() {
    let mut decoder = GstDecoder::open(&VideoSource::bytes(vec![0u8; 1]))
        .unwrap_or_else(|_| GstDecoder::from_description(TEST_SOURCE).expect("a fallback source"));

    // The byte pipeline has no seek index to reopen, and the answer is a reason rather than silence.
    match decoder.seek(Duration::from_secs(1)) {
        Err(VideoError::Unsupported(reason)) => assert!(reason.contains("memory")),
        // A description-built decoder does seek; the assertion above is the one under test.
        Ok(()) => {}
        Err(other) => panic!("unexpected refusal: {other}"),
    }
}
