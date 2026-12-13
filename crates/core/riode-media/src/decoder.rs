// Responsibility: The decoder contract — a frame, a poll, a seek — and the one door that names a backend.

use std::sync::OnceLock;
use std::time::Duration;

use riode_core::scene::image::ImageSource;

use super::sound::Sound;
use super::source::{VideoError, VideoSource};

/// One decoded frame and the moment it is due.
///
/// The pixels arrive as an [`ImageSource`], which is the scene's own payload: a backend that produced
/// anything else would have to convert, and every conversion is a place the alpha convention can be
/// got wrong.
#[derive(Clone, Debug)]
pub struct DecodedFrame {
    /// The frame's pixels, premultiplied RGBA8 at sRGB.
    pub image: ImageSource,
    /// Presentation timestamp: how far into the stream this frame belongs.
    pub pts: Duration,
}

/// What a decoder answers when the player asks for the next frame.
///
/// Deliberately non-blocking. `poll` is called from inside a frame, and a decoder that waited for its
/// own thread would make the app's frame time a function of the file — so "nothing yet" is a state,
/// not a stall.
pub enum Poll {
    /// A frame the player may show now.
    Frame(DecodedFrame),
    /// Nothing yet. Ask again on the next frame.
    Idle,
    /// The stream ended; the frame before it is the last one.
    Ended,
    /// The decoder gave up. Reported once, then the player holds its last frame.
    Failed(VideoError),
}

/// A video backend, as this crate needs one.
///
/// Five questions and a door. Nothing here says how the bytes are decoded or on which thread, which is
/// what lets an implementation own a decoder thread, a hardware path or a subprocess without the
/// player knowing.
pub trait Decoder {
    /// The next frame, without waiting.
    fn poll(&mut self) -> Poll;

    /// Moves the stream to `to`. The frames that follow carry their own timestamps again.
    fn seek(&mut self, to: Duration) -> Result<(), VideoError>;

    /// The stream's length, when the container states one.
    fn duration(&self) -> Option<Duration>;

    /// The frame size in device px; `(0, 0)` before it is known.
    fn size(&self) -> (u32, u32);

    /// Runs or suspends the clip.
    ///
    /// The player's pause reaches the backend through here, because a sink that keeps running while
    /// the picture is frozen is a clip that plays its sound over a still frame. A backend with no
    /// sink of its own has nothing to do and says so by ignoring this.
    fn set_playing(&mut self, _playing: bool) {}

    /// Applies the player's [`Sound`] to the backend's sink.
    fn set_sound(&mut self, _sound: Sound) {}

    /// The position of the clock this decoder offers as master, when it offers one.
    ///
    /// `None` means *no sound is flowing*: the player then keeps time from its own frame ticks,
    /// exactly as a silent clip always has. Asked once per frame, so it must not block.
    fn clock(&self) -> Option<Duration> {
        None
    }

    /// Releases the decoder's resources. Called when the player is dropped or adopts another source.
    fn close(&mut self) {}
}

/// How a backend is opened from a source.
pub type DecoderFactory = fn(&VideoSource) -> Result<Box<dyn Decoder>, VideoError>;

/// The installed backend, if one was installed.
///
/// One per process: a second backend would be a second decoder stack linked into the same binary, and
/// nothing would decide which one answers. `set` fails rather than replacing, so an accidental double
/// install is visible at the call site that returns `false`.
static FACTORY: OnceLock<DecoderFactory> = OnceLock::new();

/// Installs the process's decoder backend.
///
/// Returns `false` when a backend was already installed — the first one wins, because the alternative
/// is a frame drawn by one decoder and a duration reported by another.
pub fn install_decoder(factory: DecoderFactory) -> bool {
    FACTORY.set(factory).is_ok()
}

/// Opens `source` with the installed backend.
///
/// [`VideoError::NoDecoder`] when no backend was installed: the app forgot its `install`, or the build
/// has no decoder crate. That is a degradation an author can see and fix, not a panic.
pub fn open_decoder(source: &VideoSource) -> Result<Box<dyn Decoder>, VideoError> {
    match FACTORY.get() {
        Some(factory) => factory(source),
        None => Err(VideoError::NoDecoder),
    }
}

/// Whether a backend is installed. True after the first successful [`install_decoder`].
#[must_use]
pub fn has_decoder() -> bool {
    FACTORY.get().is_some()
}
