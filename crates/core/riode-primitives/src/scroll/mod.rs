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
    pub(super) use crate::view;
}

pub mod area;
pub mod axes;
pub mod axis;
pub mod autoscroll;
pub mod bindings;
pub mod channel;
pub mod clamp;
mod clamp_install;
mod drag;
mod frame;
pub mod gesture;
pub mod handle;
pub mod info;
pub mod motion;
mod release;
pub mod report;
pub mod snap;
pub mod style;
pub mod thumb;
pub mod tracks;
pub mod view;
pub mod window;

pub use axes::ScrollAxes;
pub use channel::ScrollAxisChannel;
pub use axis::{finalize_scroll, AxisSettlement, ScrollAxis};
pub use handle::{use_scroll, ScrollHandle, ScrollViewport, ScrollerStyle};
pub use style::{default_scroller_style, set_default_scroller_style, ScrollDevice};
pub use area::{scroll_area, ScrollArea, SCROLL_AREA};
pub use tracks::{ScrollTrack, TrackEdit};
pub use window::{
    open_extent, Coord, CoordRange, Edge, ExtentAxis, Grow, Reach, ScrollWindow, Span,
};
pub use report::{OnScroll, ScrollOffsets};
pub use info::{ScrollInfo, ScrollInfoExt};
pub use motion::{Regime, Release, ScrollMotion};
pub use snap::{ScrollSnap, SnapGeometry};
pub use view::{ScrollView, ScrollViewProps, ScrollViewPropsBuilder};

/// How far past its content a viewport may be dragged when it does not bounce.
pub const DEFAULT_OVERSCROLL: f32 = 512.0;
/// One wheel line, and one arrow press, in logical px.
pub const SCROLL_LINE: f32 = 40.0;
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
