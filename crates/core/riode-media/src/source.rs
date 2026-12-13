// Responsibility: What a video box plays, and the errors a decoder may answer with.

use std::fmt;
use std::path::PathBuf;

/// Where the frames come from.
///
/// Two shapes, because a video in an application is one of two things: a file it can name, or bytes
/// it already holds — an embedded asset, a download, something a test wrote. Nothing here says how
/// the bytes are decoded; that is the backend's business, and this crate never learns which one ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoSource {
    /// A container on disk, opened by path.
    File(PathBuf),
    /// A container already in memory.
    ///
    /// The backend typefinds it, so the format is not stated here: an author who has bytes should
    /// not also have to know what a muxer is.
    Bytes(std::sync::Arc<Vec<u8>>),
}

impl VideoSource {
    /// A source from bytes already in memory.
    #[must_use]
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self::Bytes(std::sync::Arc::new(bytes.into()))
    }

    /// A source from a path.
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File(path.into())
    }
}

/// Why a video could not be opened or could not continue.
///
/// A closed set of three answers, because an author has three different things to do about them: pick
/// a different file, install a decoder, or report a bug to the backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoError {
    /// No backend is installed, or the installed one declined this source.
    ///
    /// The app forgot `riode_media_gst::install()`, or the build has no decoder crate at all. The box
    /// still lays out and draws nothing, which is the same degradation an unloaded picture has.
    NoDecoder,
    /// The source is not something this backend decodes — a missing file, an unknown container, a
    /// codec the installation lacks.
    Unsupported(String),
    /// The decoder failed after it had started.
    Failed(String),
}

impl VideoError {
    /// A one-line description, the same text [`fmt::Display`] prints.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::NoDecoder => "no video decoder is installed",
            Self::Unsupported(reason) | Self::Failed(reason) => reason,
        }
    }
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for VideoError {}
