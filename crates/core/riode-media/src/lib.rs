// Responsibility: The video seam — a decoder contract, and the player a video box draws from.

//! A clip in a box, without a codec in the dependency graph.
//!
//! Three doors, and the middle one is the reason this crate exists:
//!
//! - [`Decoder`] is what a backend implements: frames out with the timestamp each is due at, seeks
//!   in, a duration when the container states one.
//! - [`install_decoder`] is what a backend crate calls *once* at startup. This crate never names a
//!   media library, so an app chooses one without it knowing it happened — and a build with no
//!   backend installed still compiles, lays out and draws nothing.
//! - [`use_video`] is what a view calls. It returns a [`VideoPlayer`], which is a handle: playing is
//!   not a property of a box, so the box only draws what the handle writes.
//!
//! The DSL surface stays one prop: `<video src={player.image()} />`. The image leaf already draws a
//! live handle, so a clip needs no element of its own beyond the tag name.
//!
//! ## The clock policy
//!
//! Stated once here because it is what makes a clip affordable:
//!
//! - A frame is shown when the stream's own timestamp says it is due, never earlier.
//! - A frame that is already late when it arrives is **dropped**: the playhead is where the clock is,
//!   not where the decoder is, so a slow machine shows fewer frames rather than old ones.
//! - The last frame is held at end of stream.
//! - A paused clip asks for nothing, so the loop goes back to sleeping.
//!
//! There is no audio yet, so the video's timestamps *are* the clock. When an audio sink arrives it
//! becomes the master, and every rule above still reads the same way.

mod decoder;
mod player;
mod playback;
mod source;

pub use decoder::{
    has_decoder, install_decoder, open_decoder, DecodedFrame, Decoder, DecoderFactory, Poll,
};
pub use player::{use_video, VideoPlayer};
pub use source::{VideoError, VideoSource};

#[cfg(test)]
#[path = "player_tests.rs"]
mod player_tests;
