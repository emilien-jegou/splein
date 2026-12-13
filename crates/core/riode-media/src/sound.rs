// Responsibility: The sound a player asks for — one gain, one mute — and no notion of a device.

/// How loud a clip should be.
///
/// Two numbers and nothing else. A backend may map them onto one element or three, and a type that
/// named a device or a mixer would be a player that only works on one platform — which is exactly
/// what the seam exists to avoid.
///
/// `Default` is full and audible, so a clip that plays has sound without the app saying anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// The sink's gain, `0.0`..=`1.0`. A backend that supports more is free to allow it; the player
    /// clamps what it sends so a UI slider cannot go out of range.
    pub volume: f32,
    /// Whether the sink is silenced.
    ///
    /// Distinct from `volume == 0.0` in one way that matters: a silenced sink stops being the master
    /// clock, so the picture keeps playing on its own timestamps instead of waiting for a device that
    /// may not be running at all.
    pub muted: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
        }
    }
}

impl Sound {
    /// Whether the sink makes a noise — which is also whether it may drive the clock.
    #[must_use]
    pub fn audible(self) -> bool {
        !self.muted && self.volume > 0.0
    }

    /// The same sound at `volume`, clamped to the range a sink accepts.
    #[must_use]
    pub fn with_volume(self, volume: f32) -> Self {
        Self {
            volume: volume.clamp(0.0, 1.0),
            ..self
        }
    }

    /// The same sound, silenced or not.
    #[must_use]
    pub fn with_muted(self, muted: bool) -> Self {
        Self { muted, ..self }
    }
}
