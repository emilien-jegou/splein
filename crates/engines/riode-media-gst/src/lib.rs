// Responsibility: The GStreamer backend — install, and the one door the seam's factory takes.

//! `<video>` in a build that has a codec.
//!
//! This crate is the *only* place in the tree that names GStreamer, and it names nothing riode's DSL
//! knows about. An app calls [`install`] once at startup; the seam then opens every clip through
//! [`GstDecoder`] and no other crate learns a codec exists.
//!
//! Why GStreamer, and not a bundled `libav`: the packaging target is Flatpak, where
//! `org.freedesktop.Platform` ships the runtime and `org.freedesktop.Platform.codecs-extra` ships the
//! patent-encumbered half. A decoder that would be a build dependency everywhere else is the
//! platform's own there, so this adds no codec binary to the image the app ships in.

mod decoder;
mod graph;
mod pipeline;
mod thread;

pub use decoder::GstDecoder;

use riode_media::{Decoder, VideoError, VideoSource};

/// Makes every later `<video>` decode through GStreamer.
///
/// Returns `false` when another backend was already installed — the first one wins, because two
/// decoders would disagree about the same file's duration.
pub fn install() -> bool {
    riode_media::install_decoder(open)
}

/// The seam's factory: one decoder per source, or the reason there is none.
fn open(source: &VideoSource) -> Result<Box<dyn Decoder>, VideoError> {
    GstDecoder::open(source).map(|decoder| Box::new(decoder) as Box<dyn Decoder>)
}

#[cfg(test)]
#[path = "decoder_tests.rs"]
mod decoder_tests;
