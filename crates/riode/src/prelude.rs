// Responsibility: Application-facing prelude — the vocabulary and the engine, plus the app crate's own.

//! One rung above the vocabulary: `riode_primitives::prelude` is the tags and the engine, and this
//! adds the four names only an app crate has — `App`, the paint values it publishes at their own
//! path, the `*_attr` dispatch macros a `view!` invokes, and the grammar macros the façade hosts.
//!
//! A name is never restated here for convenience. If the vocabulary can export it, it does; this
//! file is the difference, which is what keeps three preludes additive instead of three lists that
//! drift.

pub use riode_primitives::prelude::*;
// The facade's App, not core's: the engine core is font-agnostic, so the font bootstrap lives HERE
// (see lib.rs). `#[allow(hidden_glob_reexports)]` because core's `App` arrives through the
// vocabulary's prelude and this one deliberately replaces it for every `use riode::prelude::*`.
#[allow(hidden_glob_reexports)]
pub use crate::App;
pub use crate::GroupPaintProps;
// The paint values an attribute takes, at the app's own path, so `fill={Paint::solid(0x1C1C22)}`
// and `riode::paint::Paint` are one name. `Shape` stays in `riode::paint` — it shares its name with
// the `shape=` slot's builder and a glob would put two `Shape`s in every file.
pub use crate::paint::{
    ColorMatrix, Fill, Gradient, LightEnvironment, MaskBand, MaskBox, MaskDots, MaskEllipse,
    MaskInset, MaskPolygon, MaskStroke, Paint, Shadow, SideStroke, Sides, Stroke, LIGHT,
};
// A length with the unit it was written in. `stroke!` answers a `(Measure, Color)` pair and a
// `Stroke` holds one, so an app that builds either by hand names this type.
pub use riode_core::foundation::Measure;
// The distance the DSL's own props hold, and the one an app names when it hands a length to a prop
// by hand: `fs={size.map(|s| Length::from(s * 0.6))}`, `rounded={Length::pixels(1.0)}`. `Measure` is
// what a *grammar* answers; `Length` is what a *prop* holds, and the two differ because a computed
// number is points and a written one may name the device.
pub use riode_core::foundation::Length;
// The component attribute dispatches (T6.2): one `*_attr` macro per
// component, invoked by every `view!` that instantiates the component.
pub use riode_core::Provider_attr;
// The two field components' dispatch macros. `#[macro_export]` puts them at the vocabulary's crate
// root, and a `macro_export` the `Props` derive generated cannot be re-exported from the crate that
// defines it, so the door is here — the same reason `SlotProps_attrs` is. Without them a page that
// writes `<Input>` fails with "cannot find macro `Input_attr`", a name no author can guess.
#[cfg(feature = "field")]
pub use riode_primitives::{Input_attr, TextArea_attr};
// The placement surface a component opts into (`#[prop(expand)] placement: SlotProps`), and the
// dispatch a tag writing `span=`/`at=`/`self-*` resolves. It has to be re-exported from *here*
// rather than from the vocabulary: a `#[macro_export]` macro the `Props` derive generated cannot be
// named by an absolute path inside the crate that defines it.
pub use riode_primitives::SlotProps_attrs;
#[cfg(feature = "input")]
pub use riode_primitives::{Focusable_attr, FocusScope_attr};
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
// The two asset macros stay here because they are the façade's: they read the file at expansion and
// emit the loader call this crate's `image` module exposes. `view!`, `LeafElement`, `Props` and
// `ViewProps` arrive through the vocabulary's prelude.
pub use riode_primitives_macros::{include_image, include_svg};
