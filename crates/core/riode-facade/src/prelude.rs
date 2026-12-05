// Responsibility: Application-facing prelude re-exporting core engine runtime and all element widgets.

pub use riode_core::prelude::*;
// The facade's App, not core's: the engine core is font-agnostic, so the
// font bootstrap lives HERE (see lib.rs). Explicit re-export beats the
// glob's core App for every `use riode::prelude::*` caller.
#[allow(hidden_glob_reexports)]
pub use crate::App;
pub use crate::GroupPaintProps;
pub use riode_core::dsl::PropsWhen;
pub use riode_elements::group::{GroupHandlers, GroupShorthands};
pub use riode_elements::scroll::{
    scroll_area, use_scroll, use_scroll_tracks, Coord, CoordRange, Edge, Grow, OnScroll, Reach,
    ScrollArea, ScrollAxes, ScrollAxis, ScrollHandle, ScrollTrack, ScrollView, ScrollViewProps,
    ScrollWindow, Span, TrackEdit, Scrollbar,
};
// The component attribute dispatches (T6.2): one `*_attr` macro per
// component, invoked by every `view!` that instantiates the component.
pub use riode_core::Provider_attr;
pub use riode_elements::ScrollView_attr;
pub use riode_input::{Focusable_attr, FocusScope_attr};
pub use riode_elements::text::props::{text_color, TextViewProp};
pub use riode_elements::{g, group, img, svg, text, vec};
pub use riode_elements::{group::GroupElement, image::ImageElement, text::TextElement, vector::VectorElement};
pub use riode_elements::{use_gesture, Drag};
pub use riode_elements_macros::{include_image, include_svg, view, LeafElement, ViewProps};
