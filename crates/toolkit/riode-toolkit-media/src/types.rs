// Responsibility: Wire-to-native types for MPRIS players.

use std::time::Duration;

/// Playback state (`PlaybackStatus`, wire string).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    #[default]
    Paused,
    Stopped,
}

impl PlaybackStatus {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "Playing" => Self::Playing,
            "Stopped" => Self::Stopped,
            _ => Self::Paused,
        }
    }
}

/// Loop mode (`LoopStatus`, wire string).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopStatus {
    #[default]
    None,
    Track,
    Playlist,
}

impl LoopStatus {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "Track" => Self::Track,
            "Playlist" => Self::Playlist,
            _ => Self::None,
        }
    }
}

/// One track's metadata, the fields a media widget shows. Absent fields stay
/// `None` (players lie about which xesam keys they fill — never assume).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Track length as a duration; `None` for streams without a length.
    pub length: Option<Duration>,
    /// Art URL (file://, http://, …).
    pub art_url: Option<String>,
    /// NM-style track id (`/org/mpris/MediaPlayer2/Track/…`); set-position
    /// targets this.
    pub track_id: Option<String>,
}
