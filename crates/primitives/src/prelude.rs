// Responsibility: The vocabulary's prelude — one import for writing a tag by hand or shipping a tag.

//! `use riode_primitives::prelude::*;` is the whole vocabulary an author names.
//!
//! Three preludes, one per rung, each the one below it plus its own names: `riode_core::prelude`
//! (the engine), this one (that, plus the tags and their values), and `riode::prelude` (this, plus
//! the app's `App`). A peer crate that ships tags takes this crate and imports *this*; it never
//! reaches for the facade, which would drag a window and a runner into a widget library.
//!
//! The engine's names are here because a tag author writes both in one file: a function that
//! returns `impl IntoElement` needs `IntoElement`, and a component that states a value needs
//! `Signal`, `Prop` and `Color`. Making a peer import the engine separately would be asking it to
//! know the ladder, which is the thing the prelude exists to hide.
//!
//! What is deliberately not here: the grammar macros (`fill!("…")`, `drag!("…")`) stay beside the
//! crate root, because a macro and a module of the same name coexist and a glob that carried all
//! eleven would make `use riode_primitives::prelude::*` shadow an author's own `filter`. The
//! builders (`Paint::solid`, `Shadow::web_like`) are here, so the by-hand spelling of every slot is.

pub use riode_core::prelude::*;

// The tags. `g`/`group` are one tag under two spellings, and `col`/`row` are the axis-baked forms.
pub use crate::{g, group, img, text};
pub use crate::group::{col, row, GroupElement};
pub use crate::image::{AnimatedImage, Animation, Frame, ImageData, ImageElement, use_animation};
pub use crate::text::TextElement;

// The one tag family whose presence is a feature, so its name is gated with it.
#[cfg(feature = "svg")]
pub use crate::svg;
#[cfg(feature = "video")]
pub use crate::{media, video, use_video, VideoError, VideoPlayer, VideoSource};
#[cfg(feature = "vec")]
pub use crate::{vec, vector::VectorElement};
// The two boxes, not `field::*`: the module also carries the palette constants a form kit is built
// from (`ACCENT`, `FOCUS_RING_WIDTH`), and a glob of those made `ACCENT` ambiguous in every example
// that already had one. A prelude names types; a palette is imported where it is used.
// The props types ride with them: a `view!` arm builds `InputProps` by name, so a page that writes
// `<Input>` needs the type in scope as much as the component. `Focusable`/`FocusScope` state theirs
// below for the same reason.
#[cfg(feature = "field")]
pub use crate::field::{Input, InputProps, TextArea, TextAreaProps};

// The paint values every painted slot takes: `fill={Paint::solid(0x1C1C22)}` needs no second
// import. The grammar macro for each of them stays at the crate root (see the module note).
pub use crate::primitives::effects::ColorMatrix;
pub use crate::primitives::fill::{Fill, Gradient, GradientKind, Paint};
pub use crate::primitives::shadow::{Shadow, ShadowLayer};
pub use crate::primitives::stroke::{OutsetStroke, Stroke};
// The named props a view states with braces (`shape=`, `outline=`, `blend={{ … }}`) are NOT here.
// Every marker in `props` is spelled like the slot it fills and lives in the *value* namespace, so a
// glob of it turns an ordinary `let shadow = shadow!("0pt 8pt 24pt #00000066")` into a pattern match
// against a unit struct — the façade's own `paint_grammar_macros` test failed exactly that way when
// this line existed. A page that states a slot by name imports the marker it needs
// (`use riode_primitives::props::shape;`), which is a deliberate act rather than a prelude's side
// effect.

// The prop bundles a wrapper component takes and spreads onto its own box, so a component never
// re-declares `fill`/`stroke`/`x`/`gap` one at a time.
pub use crate::group::{
    GroupFlowProps, GroupHandlers, GroupMarkerProps, GroupPositionProps, GroupProps, GroupShorthands,
    SlotProps,
};
// `SlotProps`'s dispatch macro (`SlotProps_attrs!`) is deliberately NOT re-exported here: a
// `#[macro_export]` macro the `Props` derive generated cannot be named by an absolute path inside
// the crate that defines it, so the re-export lives one rung up, in `riode::prelude`.

// A gesture is a value a box claims (`drag!("\"card\"")`) and a hook reads (`use_gesture`).
pub use crate::drag_spec::DragSpec;
pub use crate::drag_value::{DragAxis, DragValue};
pub use crate::gesture::{use_gesture, Drag};

// The viewport. Its axis model is unconditional — a scrolling box is a box — so the two words the
// tag states are here whatever the features say, and the machinery they imply is with its feature.
pub use crate::scroll::{ScrollAxes, ScrollAxis};
#[cfg(feature = "scroll")]
pub use crate::scroll::{
    default_scroller_style, open_extent, scroll_area, set_default_scroller_style, use_scroll, Coord,
    CoordRange, Edge, ExtentAxis, Grow, OnScroll, Reach, ScrollArea, ScrollDevice, ScrollHandle,
    ScrollTrack, ScrollWindow, ScrollerStyle, Span, TrackEdit, ViewportOptions, DEFAULT_OVERSCROLL,
};

// The controller a scoped component reads: `use_input()` is the router, not the event vocabulary
// (that is core's, and it arrives with `riode_core::prelude`).
#[cfg(feature = "input")]
pub use crate::input::{
    use_control, use_input, ControlKey, ControlRef, FocusMode, FocusScope, FocusScopeProps, Focusable,
    FocusableProps, InputController, TabIndex,
};

// The typography a `<text>` or a `text:` attribute names, at the path a view spells.
pub use crate::text::props::{text_color, TextViewProp};

// The macros a peer writes tags with: the view syntax itself, the derive that turns a struct into
// an element, and the two prop derives a component's record is built from.
pub use crate::view;
pub use riode_primitives_macros::{LeafElement, Props, ViewProps};
