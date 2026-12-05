// Responsibility: Application facade joining core runtime, built-in elements, and client integrations.

// The `view!` macro emits absolute `::riode::…` paths; this crate *is* `riode`, so it
// needs the name to resolve to itself when it expands its own elements.
extern crate self as riode;

pub use riode_core::*;
// The one text module at last: `riode::text` IS the elements module (builder
// + shaping stack + selection math). The engine core holds no text at all.
pub use riode_elements::text;
pub use riode_elements::{g, group, svg};
// The call-site grammar macros. Every one of them parses its literal with the
// same `riode-grammar` parser the matching `view!` attribute uses at startup, so
// a typo is a build error here rather than a panic in the app.
pub use riode_elements_macros::{drag, filter, text_shadow, transition};
// The drag spec and the node it binds to: `drag!("…")` builds the value,
// `.bind()` claims this node's slots for it. The spec is also `FromStr`, for
// data that only exists at run time.
pub use riode_elements::{DragAxis, DragSpec, DragValue};
// The client-side input layer: focus, tab order, key routing. A plugin over the engine, not
// part of it — re-exported here so a demo reaches it through the one name it already uses.
pub use riode_input;
pub use riode_elements_macros::bake_src;
pub mod dev;

pub use crate::bundle_props::GroupPaintProps;
// T5.6: the positional passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_elements::group::GroupPositionProps;
// T5.7: the paint-marker passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_elements::group::GroupMarkerProps;
// The child-flow passthrough bundle a component spreads onto its own `<col>`/`<row>`.
pub use riode_elements::group::GroupFlowProps;

/// Hidden runtime-contract re-export used by generated element macro paths.
#[doc(hidden)]
pub use riode_elements as __elements;

/// Hidden runtime-contract re-export used by generated primitive macro paths.
#[doc(hidden)]
pub use riode_primitives as __primitives;

/// Application configuration namespace that installs the text runtime bootstrap.
///
/// The returned core builder keeps its full fluent API; the facade-owned hook loads configured
/// fonts (or the embedded default) immediately before the first root build.
pub struct App;

mod bundle_props;

/// Application-facing raster-image elements and their asset loader.
pub mod image {
    pub use riode_elements::image::*;
    pub use riode_image_assets::{load_asset, ImageProcessor};
}

pub use image as img;

impl App {
    /// Creates the facade's core application builder and installs text-font setup.
    pub fn config() -> app::AppConfig {
        app::AppConfig::new().before_run(|config| {
            if config.fonts().is_empty() {
                text::load_font(text::DEFAULT_FONT);
            } else {
                for font in config.fonts() {
                    text::load_font(font);
                }
            }
        })
    }
}

/// The grammar namespace (T6.3): every build-time literal grammar the
/// framework ships, under one addressable path. `#[grammar(...)]` on a
/// `#[props]` bundle field or a `#[component]` argument names a module here (or
/// a full custom macro path); `view!` lowers string literals through them at
/// macro expansion.
///
/// Every macro here is a **compile-time** parse: the literal is read while the
/// caller compiles, so a typo is an error at the literal rather than a panic at
/// startup. That is the difference between this namespace and the attribute it
/// mirrors — `fill="…"` in a `view!` reaches a setter, `fill!("…")` never
/// reaches the process. They lower to the same value, so a theme, a test
/// fixture and a view can share one spelling.
///
/// The grammar each one reads is stated in its own doc; the runtime twins
/// (`FromStr` on the value type) exist for strings that only arrive at run time.
pub mod grammar {
    /// The `fill` grammar: a named colour, a hex colour (`#RGB`, `#RGBA`,
    /// `#RRGGBB`, `#RRGGBBAA` — the same list `Color::from` reads), or a gradient
    /// such as `linear-gradient(90deg, #ff0000, #0000ff)`. Lowers to a `Color`
    /// (flat) or a `Gradient`.
    pub use riode_elements::group::syntax::fill::__prop as paint;
    /// The `shadow` grammar: `[inset] <x> <y> <blur> [<spread>] [<colour>]`, a
    /// one-number Material elevation, `none`, or layers separated by top-level
    /// commas. Lowers to a `Shadow`.
    pub use riode_elements::group::syntax::shadow::__prop as shadow;
    /// The `stroke` grammar: `<width> <colour>`. Lowers to a `(f32, Color)` pair.
    pub use riode_elements::group::syntax::stroke::__prop as stroke;
    /// The `outline` grammar: `<width> <colour> [<offset>]`. Lowers to a
    /// `(f32, Color, f32)` triple.
    pub use riode_elements::group::syntax::outline::__prop as outline;
    /// The `shape` grammar: a named corner family and its parameters —
    /// `squircle 12 2.4`, `round 8`, `bevel 4`. Lowers to a `ShapeContainer`.
    pub use riode_elements::group::syntax::shape::__prop as shape;
    /// The `mask` grammar: terms over `box(r[, feather])`, `ellipse([feather])`
    /// and `band(angle, width[, feather])`, combined with `plus`, `minus` or
    /// `and` — `box(24) minus band(45, 40)`. Lowers to a `Mask`.
    pub use riode_elements::group::syntax::mask::__prop as mask;
    /// The `transform` grammar: terms over `translate <x> <y>`, `rotate
    /// <degrees>`, `scale <factor>`, composed left to right. Lowers to a
    /// `Transform`.
    pub use riode_elements::group::syntax::transform::__prop as transform;
    /// The `size` grammar: `fill`/`stretch`, `fit`, `fold`/`fill-min`, a pixel
    /// value, a percentage, or a viewport unit (`vw`, `vh`, `vmin`, `vmax`).
    /// Lowers to a `Size` — the same vocabulary `Size::from` accepts, so
    /// `w="100vw"` compiles.
    pub use riode_elements::group::syntax::sizing::__prop as sizing;
}

/// The grammar macros at the crate root, where a call site reads them.
///
/// `fill!` is the grammar named `paint` inside [`grammar`](self::grammar) —
/// `fill` is what the attribute is called, so it is what the macro is called.
///
/// Only the grammars with more than one part to order earn a macro: `shadow`,
/// `fill`, `stroke`, `outline`, `shape`, `mask`, `transform`, plus `filter` and
/// `text_shadow`, whose lists and layers are the reason a string form exists.
/// A prop whose string form is one word or one number is spelled as its value
/// (`CursorIcon::Grab`, `8.0`) — a macro there renames a constant instead of
/// shortening a grammar.
///
/// `filter!` and `text_shadow!` are proc macros like `transition!`, not
/// re-exports of a `syntax` wrapper, because neither prop has a string setter to
/// wrap: their literals lower straight to a value (`ColorMatrix`,
/// `GlyphShadow`) that the typed prop accepts.
pub use grammar::paint as fill;
/// `shadow!("0 8 24 #00000066")` — a `Shadow`, parsed while compiling.
pub use grammar::shadow;
/// `stroke!("1 #FFFFFF11")` — a `(width, colour)` pair, parsed while compiling.
pub use grammar::stroke;
/// `outline!("2 #00000066")` — a `(width, colour, offset)` triple.
pub use grammar::outline;
/// `shape!("squircle 12 2.4")` — a `ShapeContainer`.
pub use grammar::shape;
/// `mask!("box(24) minus band(45, 40)")` — a `Mask`.
pub use grammar::mask;
/// `sizing!("100vw")` — a `Size`, parsed while compiling. The run-time twin is
/// `Size::from`, which accepts the same words.
pub use grammar::sizing;
/// `transform!("translate 0 4 rotate 2")` — a `Transform`.
pub use grammar::transform;

pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_elements::group::GroupElement;
}

pub mod prelude;
