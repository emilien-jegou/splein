// Responsibility: Application-facing prelude re-exporting core engine runtime and all element widgets.

pub use riode_core::prelude::*;
// The facade's App, not core's: the engine core is font-agnostic, so the
// font bootstrap lives HERE (see lib.rs). Explicit re-export beats the
// glob's core App for every `use riode::prelude::*` caller.
#[allow(hidden_glob_reexports)]
pub use crate::App;
pub use crate::GroupPaintProps;
// The paint values an attribute takes, so `fill={Paint::solid(0x1C1C22)}` needs no second
// import and no hidden crate path. `Shape` stays in `riode::paint` — it shares its name with
// the `shape=` slot's builder and a glob would put two `Shape`s in every file.
pub use crate::paint::{
    ColorMatrix, Fill, Gradient, LightEnvironment, MaskBand, MaskBox, MaskEllipse, Paint, Shadow,
    Stroke, LIGHT,
};
pub use riode_primitives::group::{GroupHandlers, GroupShorthands};
// `ScrollView` rides here because a tag needs it; its *props record* rides beside it because the
// by-hand spelling is the builder — `ScrollViewProps::builder().w(…).children(…).build()` —
// and the positional `ScrollView(…)` the component macro also generates takes one argument per
// attribute. The builder is the advertised way to build a viewport without a `view!`.
pub use riode_primitives::scroll::{ScrollAxes, ScrollAxis};
#[cfg(feature = "scroll")]
pub use riode_primitives::scroll::{
    default_scroller_style, open_extent, scroll_area, set_default_scroller_style, use_scroll, Coord,
    CoordRange, Edge, ExtentAxis, Grow, OnScroll, Reach, ScrollArea, ScrollDevice, ScrollHandle,
    ScrollTrack, ScrollView, ScrollViewProps, ScrollViewPropsBuilder, ScrollWindow, ScrollerStyle,
    Span, TrackEdit,
};
// The component attribute dispatches (T6.2): one `*_attr` macro per
// component, invoked by every `view!` that instantiates the component.
pub use riode_core::Provider_attr;
#[cfg(feature = "scroll")]
pub use riode_primitives::ScrollView_attr;
#[cfg(feature = "input")]
pub use riode_primitives::{Focusable_attr, FocusScope_attr};
pub use riode_primitives::text::props::{text_color, TextViewProp};
pub use riode_primitives::{g, group, img, text};
#[cfg(feature = "svg")]
pub use riode_primitives::svg;
#[cfg(feature = "vec")]
pub use riode_primitives::{vec, vector::VectorElement};
pub use riode_primitives::{group::GroupElement, image::ImageElement, text::TextElement};
pub use riode_primitives::{use_gesture, Drag, DragAxis, DragSpec, DragValue};
// The grammar macros ride the prelude so a demo spells `drag!("…")` without a
// second import: the literal is parsed while compiling, by the parser the
// `view!` attribute path also uses.
// `drag!("…")` parses the spec while compiling and `.bind()` claims the node's
// slots for it, so the sugar is the whole spelling — there is no `use_drag!`.
pub use crate::{drag, transition};
// The paint-side grammar macros, so a theme and a view spell one vocabulary.
// They share their names with `riode::grammar` modules and with props of the
// same name; a macro lives in its own namespace, so all of them coexist.
pub use crate::{fill, filter, glyph_shadow, mask, outline, shadow, shape, sizing, stroke, transform};
pub use riode_primitives_macros::{include_image, include_svg, view, LeafElement};
// A component's own attribute bundle: `#[derive(Props)]` on a record, one field
// per attribute, `#[prop(grammar = …)]` naming the string form each one parses.
pub use riode_primitives_macros::Props;
pub use riode_primitives_macros::ViewProps;
