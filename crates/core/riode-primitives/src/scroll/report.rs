// Responsibility: What a viewport reports — both offsets, and the one callback that hears them.

use std::cell::Cell;
use std::rc::Rc;

/// The offsets a scroll viewport is showing, both channels at once.
///
/// A two-axis viewport has two positions, so one scalar cannot report it. The struct keeps the pair
/// explicit rather than passing two `f32`s side by side, because a callback signature of
/// `(f32, f32)` is exactly the shape that gets its arguments swapped.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ScrollOffsets {
    /// The horizontal channel's offset.
    pub x: f32,
    /// The vertical channel's offset.
    pub y: f32,
}

impl ScrollOffsets {
    /// The offset along one axis, chosen by whether it is horizontal.
    pub fn along(self, horizontal: bool) -> f32 {
        if horizontal {
            self.x
        } else {
            self.y
        }
    }
}

/// A callback for [`ScrollOffsets`].
#[derive(Clone)]
pub struct OnScroll(pub Rc<dyn Fn(ScrollOffsets)>);

impl<F: Fn(ScrollOffsets) + 'static> From<F> for OnScroll {
    fn from(f: F) -> Self {
        Self(Rc::new(f))
    }
}

/// The single place a viewport's two offsets are compared and reported.
///
/// One report per viewport, shared by its per-axis clamps: each clamp notes *its* axis as it settles,
/// and the report fires the callback when the pair it now holds differs from the pair it last
/// reported. That is what lets a two-axis callback be written once instead of twice, and it keeps a
/// viewport that only moves one way from reporting a phantom companion axis — the axis that is not
/// enabled simply never notes, and stays at zero.
///
/// A frame in which both channels move fires twice (once per note). Both calls carry the pair as it
/// stood at that note, so a consumer reading only its own axis sees the right value every time, and a
/// consumer reading both sees the settled pair on the second call.
pub(crate) struct ScrollReport {
    pair: Cell<ScrollOffsets>,
    last: Cell<Option<ScrollOffsets>>,
    on_scroll: Option<OnScroll>,
}

impl ScrollReport {
    pub(crate) fn new(on_scroll: Option<OnScroll>) -> Self {
        Self {
            pair: Cell::new(ScrollOffsets::default()),
            last: Cell::new(None),
            on_scroll,
        }
    }

    /// Records one channel's new offset and reports the pair if it changed.
    pub(crate) fn note(&self, horizontal: bool, value: f32) {
        let mut pair = self.pair.get();
        let slot = if horizontal {
            &mut pair.x
        } else {
            &mut pair.y
        };
        if (*slot - value).abs() <= 1e-4 {
            return;
        }
        *slot = value;
        self.pair.set(pair);
        if self.last.get() == Some(pair) {
            return;
        }
        self.last.set(Some(pair));
        if let Some(callback) = &self.on_scroll {
            (callback.0)(pair);
        }
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod report_tests;
