// Responsibility: The paint vocabulary an app names — the value every painted slot takes, at one path.

//! The stages, values and builders behind `fill=`, `stroke=`, `shadow=`, `mask=`, `filter=`,
//! `shape=` and `blend=`.
//!
//! These values live in `riode-primitives`, which is a hidden implementation crate
//! (`riode::__primitives`) because the macro-generated paths name it. An app could not reach
//! `Paint`, `Gradient`, `Shadow` or `Stroke` at all: `fill={Paint::solid(0x1C1C22)}` did not
//! compile, so the only spelling for a paint built by hand was the grammar string
//! (`fill="solid #1C1C22"`), and every example imported `riode_primitives::…` directly — a
//! path that promises nothing.
//!
//! This module is that promise. It is the Rust half of the grammar macros: `fill!("#101014")`
//! parses a literal while compiling, and `Paint::solid(0x101014)` is the same value built by
//! hand, from a path an app can name.
//!
//! ```ignore
//! use riode::paint::{Fill, Gradient, Paint, Shadow, Stroke};
//!
//! view! {
//!     <g fill={Paint::solid(0x1C1C22)}
//!        stroke={(1.0, Color::hex(0x33333A))}
//!        shadow={Shadow::web_like().offset_x(0.0).offset_y(8.0).blur(16.0).spread(0.0).color(Color::BLACK).call()}>
//!         "panel"
//!     </g>
//! }
//! ```

/// The `mask` tree itself — the value beside its three terms, for a mask assembled in code.
pub use riode_core::foundation::mask::Mask;
/// A vector path and its stroke — `<vec stroke={...}>`'s value, and `d=`'s parsed form.
///
/// A stroke is one value, so it belongs with the other paint values rather than beside the vector
/// element: `PathStroke::new(2.0, Color::BLACK)`, `(2.0, color)` and `"2 #ff0000"` are one thing.
pub use riode_core::foundation::path::{PathData, PathStroke};
/// The `transform` stage, so a live transform is a value an app can name.
///
/// Without this path `transform=` accepted only its grammar string: the prop takes a `Transform`,
/// the type lived in a crate the macro names, and an app had no way to spell one — which made a
/// transform the one paint prop that could not follow a signal.
pub use riode_core::foundation::transform::Transform;
/// The lighting direction an elevation shadow resolves against, and the channel that declares it.
///
/// A direction is a property of the scene, not of one box, so it is declared once — `LIGHT` is the
/// context a provider hands it to, and every elevation shadow below reads it instead of the
/// default. `Shadow::elevation(8.0)` under two providers is two different shadows.
pub use riode_primitives::foundation::{LightEnvironment, LIGHT};
/// The `blur` stage: a backdrop blur, reachable as `blur=8` or `blur={Blur::new(8.0)}`.
pub use riode_primitives::primitives::blur::Blur;
/// The `filter` stage: one composed colour matrix.
pub use riode_primitives::primitives::effects::ColorMatrix;
/// What a surface slot paints: a solid colour, a gradient, or an ordered list of both.
pub use riode_primitives::primitives::fill::Paint;
/// The `fill` stage itself — the value the grammar's one material lowers to.
pub use riode_primitives::primitives::fill::{Fill, Gradient, GradientKind};
/// The `glass` material and the backend it is rendered with.
pub use riode_primitives::primitives::glass::{Glass, GlassBackend};
/// The `shadow` stage, as layers.
pub use riode_primitives::primitives::shadow::{Shadow, ShadowLayer};
/// The `shape` slot's signed-distance builders.
pub use riode_primitives::primitives::shapes::{RoundedRect, Shape, Squircle};
/// The `stroke` stage and its outset twin (`outline=`).
pub use riode_primitives::primitives::stroke::{OutsetStroke, Stroke};
/// The rule on one edge — `stroke-t/r/b/l/x/y` — and the set naming which edges it covers.
///
/// A rule is cut inside the box, so it is not a narrower `Stroke`: that one straddles the outline and
/// grows it. `SideStroke::new(Sides::BOTTOM, 1.0, colour)` is the separator a list row draws under
/// itself, at the same path as the attributes.
pub use riode_primitives::primitives::stroke::{SideStroke, Sides};
/// The `mask=` grammar read as a value — the twin of `mask="…"` and of the `mask!` macro.
///
/// `parse_mask` asserts in debug and cuts nothing in release, because a literal is checked while
/// compiling: a bad string there is a dev bug and says so. `try_parse_mask` answers with the error
/// instead, for a live `{hole}` whose text a user typed.
///
/// Two functions rather than a `FromStr` on `Mask`, because `Mask` is `riode-core`'s type and the
/// mask terms — `MaskBox`, `MaskEllipse`, `MaskBand`, `MaskPolygon` — are the primitives'; only that
/// crate can
/// name both.
pub use riode_primitives::primitives::{parse_mask, try_parse_mask};
/// The `mask` terms — what `mask="box(8)"` and `mask={MaskBox::new(8.0)}` both build.
pub use riode_primitives::primitives::{
    MaskBand, MaskBox, MaskDots, MaskEllipse, MaskInset, MaskPolygon, MaskStroke,
};

/// The prop markers `view!` names when it lowers a primitive-owned attribute.
///
/// A marker is a *type*, and the expander emits `prop::<fill>(…)` with the name the author wrote,
/// so it has to be in scope at the call site. This namespace is that import — `use
/// riode::paint::props::{fill, rounded};` — and it exists so the import names app surface instead
/// of the hidden implementation crate. When the expander resolves these absolutely (the way it
/// already does for the text markers) the import stops being needed.
pub mod props {
    pub use riode_primitives::props::*;
}
