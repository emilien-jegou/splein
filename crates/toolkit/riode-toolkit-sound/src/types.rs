// Responsibility: Sound domain types — node kinds, channels, the SoundNode value.

/// What a PipeWire node is, from its `media.class` — bitflags so shells can
/// filter (`kind.contains(NodeKind::AUDIO_SINK)`). Mirrors quickshell's
/// PwNodeType flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeKind(u8);

impl NodeKind {
    /// The empty mask: nothing tracked.
    pub const UNTRACKED: Self = Self(0);
    /// The audio media-class bit.
    pub const AUDIO: Self = Self(0b0001);
    /// The video media-class bit.
    pub const VIDEO: Self = Self(0b0010);
    /// The stream bit (application streams).
    pub const STREAM: Self = Self(0b0100);
    /// The source bit (microphones).
    pub const SOURCE: Self = Self(0b1000);
    /// The sink bit (output devices).
    pub const SINK: Self = Self(0b1_0000);
    /// The audio media-class bit.
    pub const AUDIO_SINK: Self = Self(Self::AUDIO.0 | Self::SINK.0);
    /// The audio media-class bit.
    pub const AUDIO_SOURCE: Self = Self(Self::AUDIO.0 | Self::SOURCE.0);
    /// The audio media-class bit.
    pub const AUDIO_DUPLEX: Self = Self(Self::AUDIO.0 | Self::SINK.0 | Self::SOURCE.0);
    /// The audio media-class bit.
    pub const AUDIO_OUT_STREAM: Self = Self(Self::AUDIO.0 | Self::SINK.0 | Self::STREAM.0);
    /// The audio media-class bit.
    pub const AUDIO_IN_STREAM: Self = Self(Self::AUDIO.0 | Self::SOURCE.0 | Self::STREAM.0);
    /// The video media-class bit.
    pub const VIDEO_SOURCE: Self = Self(Self::VIDEO.0 | Self::SOURCE.0);
    /// The video media-class bit.
    pub const VIDEO_SINK: Self = Self(Self::VIDEO.0 | Self::SINK.0);

    /// Whether this mask includes `other`.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Classifies a `media.class` wire value ("Audio/Sink", "Stream/Output/Audio").
    pub(crate) fn from_media_class(media_class: &str) -> Self {
        let mut kind = Self::UNTRACKED;
        for segment in media_class.split('/') {
            match segment {
                "Audio" => kind = kind | Self::AUDIO,
                "Video" => kind = kind | Self::VIDEO,
                "Stream" => kind = kind | Self::STREAM,
                // stream direction words: "Stream/Output/Audio" is a sink
                "Output" => kind = kind | Self::SINK,
                "Input" => kind = kind | Self::SOURCE,
                _ => {}
            }
        }
        if kind == Self::UNTRACKED {
            return kind;
        }
        if media_class.contains("Sink") {
            kind = kind | Self::SINK;
        }
        if media_class.contains("Source") {
            kind = kind | Self::SOURCE;
        }
        kind
    }
}

impl std::ops::BitOr for NodeKind {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}


/// One node's volume state, as the SPA `Props` param reports it: per-channel
/// linear volumes (0..1 on the wire; values above 1 are boosts), the channel
/// map, and the mute flag.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VolumeProps {
    pub channels: Vec<String>,
    pub volumes: Vec<f32>,
    pub mute: bool,
    /// The smallest step the device itself supports (0..1); -1 when unknown.
    pub volume_step: f32,
}

impl VolumeProps {
    /// The average across channels — the number a slider shows.
    pub fn average(&self) -> f32 {
        if self.volumes.is_empty() {
            return 0.0;
        }
        self.volumes.iter().sum::<f32>() / self.volumes.len() as f32
    }

    /// Sets every channel to the same volume.
    pub fn with_average(&self, volume: f32) -> VolumeProps {
        VolumeProps {
            volumes: vec![volume; self.volumes.len()],
            ..self.clone()
        }
    }
}

/// One PipeWire node as reactive state. Identity is the object serial
/// (stable across the session; ids are not). `id` is the per-session node id
/// that the verbs (pw-cli/wpctl) key on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundNode {
    pub id: u32,
    pub serial: u32,
    pub name: String,
    pub description: String,
    pub kind: NodeKind,
    pub volume: VolumeProps,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_classes_classify() {
        assert_eq!(
            NodeKind::from_media_class("Audio/Sink"),
            NodeKind::AUDIO_SINK
        );
        assert_eq!(
            NodeKind::from_media_class("Audio/Source"),
            NodeKind::AUDIO_SOURCE
        );
        assert_eq!(
            NodeKind::from_media_class("Stream/Output/Audio"),
            NodeKind::AUDIO_OUT_STREAM
        );
        assert_eq!(
            NodeKind::from_media_class("Stream/Input/Audio"),
            NodeKind::AUDIO_IN_STREAM
        );
        assert_eq!(
            NodeKind::from_media_class("Video/Source"),
            NodeKind::VIDEO_SOURCE
        );
        assert_eq!(NodeKind::from_media_class("junk"), NodeKind::UNTRACKED);
    }

    #[test]
    fn kind_flags_compose() {
        assert!(NodeKind::AUDIO_SINK.contains(NodeKind::AUDIO));
        assert!(NodeKind::AUDIO_SINK.contains(NodeKind::SINK));
        assert!(!NodeKind::AUDIO_SINK.contains(NodeKind::SOURCE));
        assert!(NodeKind::AUDIO_OUT_STREAM.contains(NodeKind::STREAM));
    }

    #[test]
    fn volume_average_and_set() {
        let props = VolumeProps {
            channels: vec!["FL".into(), "FR".into()],
            volumes: vec![0.25, 0.75],
            mute: false,
            volume_step: -1.0,
        };
        assert_eq!(props.average(), 0.5);
        let set = props.with_average(0.4);
        assert_eq!(set.volumes, vec![0.4, 0.4]);
        assert_eq!(set.channels, props.channels);
    }
}
