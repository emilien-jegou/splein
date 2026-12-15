// Architectural goal: Cohesive client-side scroll engine — viewports, the published area, track
// geometry, and the window that turns it into cells.

/// Reads a per-component value out of the hook slot, building it once per stable scope.
///
/// Both scroll viewports own the same set of `Rc<Cell<…>>` gesture cells; that a cell survives a
/// re-render is one rule, so it is written once, here, and the two viewports only say what
/// they remember.
macro_rules! memo_cell {
    ($scope:expr, $t:ty, $init:expr) => {{
        let slot = next_slot(&$scope);
        $scope
            .is_stable()
            .then(|| recall_value::<$t>(&$scope, slot))
            .flatten()
            .unwrap_or_else(|| {
                let fresh = $init;
                if $scope.is_stable() {
                    remember_value(&$scope, slot, &fresh);
                }
                fresh
            })
    }};
}

mod imports {
    pub(super) use crate::group::{group, FlowOverrides, GroupElement};
    pub(super) use crate::view;
}

// ── The box half: a `<g>` is a viewport when it states an axis.
//
// These compile whatever the feature table says, because they are what a box *is*, not what a tag
// adds: `group/mod.rs` lowers `axis=` through `ScrollAxis`, `finalize_scroll` and
// `DEFAULT_OVERSCROLL` on the path every `<g>` takes. `<scroll>` is the tag — `scroll=` on `<g>` is
// refused at the attribute table (`schema/mod.rs`, "`axis=` on `<scroll>`") — but the axis model
// behind that tag is the box's.
pub mod axes;
pub mod axis;

pub use axes::ScrollAxes;
pub use axis::{finalize_scroll, AxisSettlement, ScrollAxis};

/// How far past its content a viewport may be dragged when it does not bounce.
pub const DEFAULT_OVERSCROLL: f32 = 512.0;
/// One wheel line, and one arrow press, in logical px.
pub const SCROLL_LINE: f32 = 40.0;

// ── The viewport half: the `<scroll>` component and everything it drives.
//
// Feature `scroll`. Off, the vocabulary still lays out a scrolling box and still refuses `scroll=`
// on `<g>`; what it does not ship is the component, its handle, its bars, its snap and its
// clamps. A peer with no viewport — a list, a table, a form kit — draws none of it.
#[cfg(feature = "scroll")]
pub mod area;
#[cfg(feature = "scroll")]
pub mod autoscroll;
#[cfg(feature = "scroll")]
pub mod bindings;
// `ScrollAxisChannel` reads like box model and is not: it carries the reveal goal and the key
// motion, so it is viewport state that happens to be shaped like an axis.
#[cfg(feature = "scroll")]
pub mod channel;
#[cfg(feature = "scroll")]
pub use channel::ScrollAxisChannel;
#[cfg(feature = "scroll")]
pub mod clamp;
#[cfg(feature = "scroll")]
mod clamp_install;
#[cfg(feature = "scroll")]
mod drag;
#[cfg(feature = "scroll")]
mod frame;
#[cfg(feature = "scroll")]
pub mod gesture;
#[cfg(feature = "scroll")]
pub mod handle;
#[cfg(feature = "scroll")]
pub mod info;
#[cfg(feature = "scroll")]
mod live_props;
#[cfg(feature = "scroll")]
pub mod motion;
#[cfg(feature = "scroll")]
mod release;
#[cfg(feature = "scroll")]
pub mod report;
#[cfg(feature = "scroll")]
pub mod snap;
pub mod track_click;
#[cfg(feature = "scroll")]
pub mod style;
#[cfg(feature = "scroll")]
pub mod thumb;
#[cfg(feature = "scroll")]
pub mod tracks;
#[cfg(feature = "scroll")]
pub mod view;
#[cfg(feature = "scroll")]
pub mod viewport_options;
#[cfg(feature = "scroll")]
pub mod window;

#[cfg(feature = "scroll")]
pub use handle::{use_scroll, ScrollHandle, ScrollViewport, ScrollerStyle};
#[cfg(feature = "scroll")]
pub use style::{default_scroller_style, set_default_scroller_style, ScrollDevice};
#[cfg(feature = "scroll")]
pub use area::{scroll_area, ScrollArea, SCROLL_AREA};
#[cfg(feature = "scroll")]
pub use tracks::{ScrollTrack, TrackEdit};
#[cfg(feature = "scroll")]
pub use window::{
    open_extent, Coord, CoordRange, Edge, ExtentAxis, Grow, Reach, ScrollWindow, Span,
};
#[cfg(feature = "scroll")]
pub use report::{OnScroll, ScrollOffsets};
#[cfg(feature = "scroll")]
pub use info::{ScrollInfo, ScrollInfoExt};
#[cfg(feature = "scroll")]
pub use motion::{Regime, Release, ScrollMotion};
#[cfg(feature = "scroll")]
pub use snap::{ScrollSnap, SnapGeometry};
pub use track_click::TrackClick;
#[cfg(feature = "scroll")]
pub(crate) use view::assemble;
#[cfg(feature = "scroll")]
pub use viewport_options::ViewportOptions;

#[cfg(feature = "scroll")]
pub(crate) const THUMB_MIN: f32 = 24.0;
pub(crate) const THUMB_WIDTH: f32 = 8.0;
/// The thumb's width while the pointer is over the bar: macOS thickens the overlay once it is
/// grabbable, and 8 → 11 pt is that step.
pub(crate) const THUMB_WIDTH_HOVER: f32 = 11.0;
/// τ = 60 ms for the thickness — fast enough to read as "grab this", slow enough not to pop.
pub(crate) const LAMBDA_THICK: f32 = 16.0;
pub(crate) const THUMB_INSET: f32 = 4.0;
pub(crate) const THUMB_EDGE: f32 = 6.0;
pub(crate) const THUMB_ALPHA: f32 = 0.5;
pub(crate) const FADE_DELAY: f32 = 2.0;
pub(crate) const FADE_IN: f32 = 0.2;
pub(crate) const FADE_TIME: f32 = 0.3;
/// The strip along the track edge that pages on click: exactly the thumb's own
/// geometry, so the band and the bar cannot drift apart. It used to be a separate
/// literal 2.5× the thumb, which is how an invisible pager appeared where the eye
/// saw no track.
pub(crate) const TRACK_ZONE: f32 = THUMB_INSET + THUMB_WIDTH_HOVER;
