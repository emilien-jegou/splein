// Responsibility: The viewport vocabulary on a box — the words a `<scroll>` states about its machinery.

//! Half a viewport is the box: which way it moves, how wide, how much band. That half is the group's
//! own and is stated by [`GroupElement::scroll`](super::GroupElement::scroll), because a box that
//! states an axis *is* a viewport.
//!
//! The other half is the machine that axis implies — which bar, where a snap settles, whose signals
//! hold the offsets, what a key does. Those are stated here, on the same builder, and read once at
//! `into_element` where the viewport assembles. One tag, one node, one surface.

use super::imports::*;
use crate::scroll::TrackClick;
use super::GroupElement;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Chain;
use riode_core::reactive::prop::IntoProp;
use riode_core::reactive::Signal;

impl GroupElement {
    /// The viewport words, minting the default the first time one is written.
    fn viewport_mut(&mut self) -> &mut ViewportOptions {
        self.viewport.get_or_insert_with(ViewportOptions::default)
    }

    /// Which bar this viewport draws: `scrollbar="auto"`, `"overlay"`, `"always"`, `"hidden"`.
    ///
    /// Unstated, it inherits the app's answer (`set_default_scroller_style`), which is
    /// `Automatic` — the platform's own "based on mouse or trackpad" setting.
    pub fn scrollbar(mut self, style: impl IntoProp<ScrollerStyle>) -> Self {
        self.viewport_mut().style = Some(style.into_prop());
        self
    }

    /// What a click in the track does: `track-click="page"` (the default) or `"spot"`.
    ///
    /// The track is the band beside the thumb, and the two answers are different controls: `page`
    /// moves by most of the viewport toward the pointer, `spot` jumps so the clicked place reaches
    /// the pointer. A menu that reads "click in the scroll bar to: jump / page" is choosing this, and
    /// holding the platform's inverse modifier (Option/Alt) over a click gives the other answer once.
    pub fn track_click(mut self, click: impl IntoProp<TrackClick>) -> Self {
        self.viewport_mut().track_click = Some(click.into_prop());
        self
    }

    /// Where a released gesture settles: `snap="start"`, `"end"`, `"center"`, `"none"`.
    pub fn snap(mut self, mode: impl IntoProp<ScrollSnap>) -> Self {
        self.viewport_mut().snap = Some(mode.into_prop());
        self
    }

    /// The padding a `start`/`end` snap point is shifted by — the pair's `scroll-padding`.
    pub fn snap_offset(mut self, px: impl IntoProp<f32>) -> Self {
        self.viewport_mut().snap_offset = Some(px.into_prop());
        self
    }

    /// The app's own grip on the two channels, instead of the one the viewport mints.
    pub fn handle(mut self, handle: ScrollHandle) -> Self {
        self.viewport_mut().handle = Some(handle);
        self
    }

    /// Binds the single moving channel's offset to a signal the app owns.
    ///
    /// One signal names one channel, so it is refused when the axis moves both or neither — the
    /// same rule the component stated, now read at the box that carries the axis.
    pub fn offset(mut self, offset: Signal<f32>) -> Self {
        let axes = self.scroll.map(ScrollAxes::from);
        if !axes.is_some_and(|axes| axes.x != axes.y) {
            tracing::warn!(
                "riode: `offset=` binds one axis; `axis={:?}` needs `offsets=(x, y)` instead",
                self.scroll
            );
        }
        self.viewport_mut().offset = Some(offset);
        self
    }

    /// Binds both channels' offsets to the app's own signals — the two-axis form of `offset=`.
    pub fn offsets(mut self, pair: (Signal<f32>, Signal<f32>)) -> Self {
        self.viewport_mut().offsets = Some(pair);
        self
    }

    /// The callback that hears both offsets after every frame that moved.
    pub fn on_scroll(mut self, callback: impl Into<OnScroll>) -> Self {
        self.viewport_mut().on_scroll = Some(callback.into());
        self
    }

    /// A row pinned above the content, outside the scroll shift.
    pub fn sticky(mut self, row: impl IntoElement) -> Self {
        self.viewport_mut().sticky = Some(row.into_element());
        self
    }

    /// The ink the thumb is painted with, when the app paints its own.
    pub fn thumb_fill(mut self, ink: impl IntoProp<Chain>) -> Self {
        self.viewport_mut().thumb_fill = Some(ink.into_prop());
        self
    }

    /// Declines the key table: `<scroll no-keybinds>`.
    ///
    /// A flag rather than `keybinds=false`, because the presence is the statement: a viewport that
    /// registers no handler is what lets the key reach an enclosing view or the app's own binding,
    /// and there is no `false` to read wrongly.
    pub fn no_keybinds(mut self) -> Self {
        self.viewport_mut().keybinds = false;
        self
    }

    /// Declines the rubber band: `<scroll no-bounce>`.
    pub fn no_bounce(mut self) -> Self {
        self.viewport_mut().bounce = false;
        self
    }
}
