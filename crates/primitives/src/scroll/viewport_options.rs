// Responsibility: The words a viewport states about its own machinery, held until the box assembles.

use super::handle::ScrollHandle;
use super::report::OnScroll;
use super::snap::ScrollSnap;
use super::style::ScrollerStyle;
use super::track_click::TrackClick;
use riode_core::dsl::element::Element;
use riode_core::foundation::Chain;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::Signal;

/// What a `<scroll>` said about the machinery behind its axis.
///
/// The box's half of a viewport — which way it moves, how much band it keeps, how wide it is — is
/// stated on the [`GroupElement`](crate::group::GroupElement) itself, because those are facts about
/// the box. Everything here is a fact about the *machine* the box carries: which bar it draws, where
/// a snap settles, whose signals hold the offsets, what it does when a key arrives.
///
/// It is held on the builder rather than spelled as a second element because the viewport *is* the
/// box: one tag, one node, one surface, and the assembly reads this at `into_element` — see
/// [`crate::scroll::view`].
///
/// `Default` is the whole documented surface of a viewport that states nothing: the app's own bar
/// style, no snapping, keyboard and rubber band on.
#[derive(Clone)]
pub struct ViewportOptions {
    /// The bar to draw, or `None` to inherit the app's answer (`default_scroller_style`).
    ///
    /// Every one of the five look fields is a `Prop`, not a bare value: they are DSL props, so the
    /// author writes a literal or a signal with no second spelling — `scrollbar="overlay"` and
    /// `scrollbar={@style}` are one setter. They are read once, where the viewport assembles.
    pub style: Option<Prop<ScrollerStyle>>,
    /// Where a released gesture settles, or `None` for `None` snapping.
    pub snap: Option<Prop<ScrollSnap>>,
    /// What a click in the track does, or `None` for the platform's default (`Page`).
    pub track_click: Option<Prop<TrackClick>>,
    /// The padding a `start`/`end` snap point is shifted by.
    pub snap_offset: Option<Prop<f32>>,
    /// The app's own grip on the two channels, instead of the one the viewport mints.
    pub handle: Option<ScrollHandle>,
    /// One signal to bind the single moving channel to; refused when both move.
    pub offset: Option<Signal<f32>>,
    /// Both channels' signals, for `axis="both"`.
    pub offsets: Option<(Signal<f32>, Signal<f32>)>,
    /// The callback that hears both offsets.
    pub on_scroll: Option<OnScroll>,
    /// A row pinned above the content, outside the scroll shift.
    pub sticky: Option<Element>,
    /// The ink of the thumbs, when the app paints its own.
    pub thumb_fill: Option<Prop<Chain>>,
    /// Whether the viewport registers the key table; `no-keybinds` clears it.
    pub keybinds: bool,
    /// Whether a drag past the edge rubber-bands; `no-bounce` clears it.
    pub bounce: bool,
}

impl Default for ViewportOptions {
    fn default() -> Self {
        Self {
            style: None,
            snap: None,
            track_click: None,
            snap_offset: None,
            handle: None,
            offset: None,
            offsets: None,
            on_scroll: None,
            sticky: None,
            thumb_fill: None,
            keybinds: true,
            bounce: true,
        }
    }
}

impl ViewportOptions {
    /// The bar style this viewport draws, once the app's inherited answer is applied.
    pub fn scroller_style(&self) -> ScrollerStyle {
        self.style
            .as_ref()
            .map_or_else(super::style::default_scroller_style, Prop::evaluate)
    }

    /// Where a released gesture settles.
    pub fn snap_mode(&self) -> ScrollSnap {
        self.snap
            .as_ref()
            .map_or_else(ScrollSnap::default, Prop::evaluate)
    }

    /// What a click in the track does, before any modifier is held over it.
    pub fn track_click(&self) -> TrackClick {
        self.track_click
            .as_ref()
            .map_or_else(TrackClick::default, Prop::evaluate)
    }

    /// The padding a snap point is shifted by.
    pub fn snap_padding(&self) -> f32 {
        self.snap_offset.as_ref().map_or(0.0, Prop::evaluate)
    }

    /// The thumbs' ink, evaluated: the assembly paints with a `Chain`, not with a prop.
    pub fn thumb_ink(&self) -> Option<Chain> {
        self.thumb_fill.as_ref().map(Prop::evaluate)
    }
}
