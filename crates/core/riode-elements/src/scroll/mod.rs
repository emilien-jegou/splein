// Architectural goal: Cohesive client-side scroll engine, viewports, hooks, and virtualized scrollers.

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
pub mod report;
pub mod snap;
pub mod thumb;
pub mod view;
pub mod virtual_view;

pub use axes::ScrollAxes;
pub use channel::ScrollAxisChannel;
pub use axis::{finalize_scroll, AxisSettlement, ScrollAxis};
pub use handle::{use_scroll, RowFn, ScrollHandle, ScrollViewport, Scrollbar};
pub use report::{OnScroll, ScrollOffsets};
pub use info::{use_scroll_info, ScrollInfo};
pub use motion::{Regime, ScrollMotion};
pub use snap::{ScrollSnap, SnapGeometry};
pub use view::{ScrollView, ScrollViewProps, ScrollViewPropsBuilder};
pub use virtual_view::{VirtualScrollView, VirtualScrollViewProps, VirtualScrollViewPropsBuilder};

/// How far past its content a viewport may be dragged when it does not bounce.
pub const DEFAULT_OVERSCROLL: f32 = 512.0;
/// One wheel line, and one arrow press, in logical px.
pub const SCROLL_LINE: f32 = 40.0;
pub(crate) const THUMB_MIN: f32 = 24.0;
pub(crate) const THUMB_WIDTH: f32 = 8.0;
pub(crate) const THUMB_INSET: f32 = 4.0;
pub(crate) const THUMB_EDGE: f32 = 6.0;
pub(crate) const THUMB_ALPHA: f32 = 0.5;
pub(crate) const FADE_DELAY: f32 = 1.0;
pub(crate) const FADE_IN: f32 = 0.2;
pub(crate) const FADE_TIME: f32 = 0.3;
pub(crate) const TRACK_ZONE: f32 = 24.0;
