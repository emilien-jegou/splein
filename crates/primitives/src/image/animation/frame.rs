// Responsibility: A frame list and the timing rules that say which frame is on screen when.

//! An animation is a *list of pictures and how long each stays*. That is the whole of the model —
//! no clock, no state, no pixels being moved. Deciding which frame is due at `t` is arithmetic, and
//! keeping it arithmetic is what lets the same type serve a GIF, an APNG and a player an app drives
//! by hand.
//!
//! The timing rules are the browsers', because they were arrived at by watching real files:
//!
//! - A delay under 20 ms is read as **100 ms**. Encoders write `0` for "as fast as possible", and
//!   honouring that literally means a 200-frame sticker tries to run at 1000 fps.
//! - A one-frame list is not an animation; it is a still that happens to come in a frame list, so
//!   [`Animation::is_animated`] says so and a player can skip the whole machine.
//!
//! The list is over when its delays are spent. A looping animation starts again from zero; a
//! one-shot holds its last frame — a finished clip must not flick back to its first frame, which is
//! what "the animation stopped" looks like when it happens.

use std::sync::Arc;
use std::time::Duration;

use riode_core::scene::image::ImageSource;

/// The shortest delay a file's frame list can state before it is read as [`FLOOR_DELAY`].
pub const MIN_DELAY: Duration = Duration::from_millis(20);

/// What a sub-minimum delay is read as.
pub const FLOOR_DELAY: Duration = Duration::from_millis(100);

/// One picture and how long it stays on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The pixels this frame draws.
    pub source: ImageSource,
    /// How long it stays on screen, before the [`MIN_DELAY`] rule is applied.
    pub delay: Duration,
}

impl Frame {
    /// A frame with a stated delay.
    #[must_use]
    pub fn new(source: ImageSource, delay: Duration) -> Self {
        Self { source, delay }
    }

    /// A frame that stays for the floor delay — one picture in a list that never advances.
    #[must_use]
    pub fn still(source: ImageSource) -> Self {
        Self {
            source,
            delay: FLOOR_DELAY,
        }
    }

    /// The delay actually honoured: a sub-minimum one is read as [`FLOOR_DELAY`].
    #[must_use]
    pub fn effective_delay(&self) -> Duration {
        if self.delay < MIN_DELAY {
            FLOOR_DELAY
        } else {
            self.delay
        }
    }
}

/// A frame list and whether it repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    frames: Arc<[Frame]>,
    loops: bool,
}

impl Animation {
    /// A list that repeats from its first frame forever.
    #[must_use]
    pub fn new(frames: impl IntoIterator<Item = Frame>) -> Self {
        Self {
            frames: frames.into_iter().collect(),
            loops: true,
        }
    }

    /// One picture, as a list of one — so a still and an animation take the same door.
    #[must_use]
    pub fn still(source: ImageSource) -> Self {
        Self::new([Frame::still(source)])
    }

    /// A list that holds its last frame instead of repeating.
    #[must_use]
    pub fn once(mut self) -> Self {
        self.loops = false;
        self
    }

    /// The frames, in order.
    #[must_use]
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// How many frames the list holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether the list holds no frame at all — only a failed decode produces this.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Whether there is anything to animate: two frames or more.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Whether the list repeats when it reaches its end.
    #[must_use]
    pub fn loops(&self) -> bool {
        self.loops
    }

    /// How long one pass through the list takes, after the delay floor is applied.
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.frames.iter().map(Frame::effective_delay).sum()
    }

    /// How long one pass takes, in seconds — the unit the frame loop speaks.
    #[must_use]
    pub fn duration_secs(&self) -> f32 {
        self.duration().as_secs_f32()
    }

    /// The frame due at `elapsed` seconds into a pass.
    ///
    /// Past the end, a looping list is folded back to the start and a one-shot answers its last
    /// frame — see the module note for why those two differ. An empty list answers `0`; callers
    /// check [`is_empty`](Self::is_empty) before using the index.
    #[must_use]
    pub fn index_at(&self, elapsed: f32) -> usize {
        if self.frames.len() < 2 {
            return 0;
        }
        let total = self.duration_secs();
        if total <= 0.0 {
            return 0;
        }
        let mut t = elapsed.max(0.0);
        if t >= total {
            if !self.loops {
                return self.frames.len() - 1;
            }
            t %= total;
        }
        let mut end = 0.0;
        for (index, frame) in self.frames.iter().enumerate() {
            end += frame.effective_delay().as_secs_f32();
            if t < end {
                return index;
            }
        }
        self.frames.len() - 1
    }

    /// The frame at `index`, or `None` when the list is shorter than that.
    #[must_use]
    pub fn frame(&self, index: usize) -> Option<&Frame> {
        self.frames.get(index)
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod frame_tests;
