// Responsibility: Application facade joining core runtime, built-in elements, and client integrations.

// The `view!` macro emits absolute `::riode::…` paths; this crate *is* `riode`, so it
// needs the name to resolve to itself when it expands its own elements.
extern crate self as riode;

// ── The core contract, enumerated ────────────────────────────────────────────
//
// This list is the gate between the engine and an application: a module in
// `riode-core` becomes a `riode::` path only by being named here with the reason
// it is application surface. A `pub mod` in core is therefore not app API by
// accident — it is app API when this file says so, which is what
// `roadmap/audit.md` H4 asked the facade to be.
//
// The other half of the gate is in `crates/core/riode-core/src/lib.rs`: the
// modules this list does not name (`layout`, `pipeline`, `event`) are
// crate-private there, so an engine-internal module has no name an app can
// write even by guessing. A name that survives both halves is one an app, the
// documentation site and the element crates already spell.
//
// Adding a row is a promise of stability, not a convenience.

/// The accessibility tree: roles, the extension point an assistant reads.
pub use riode_core::a11y;
/// Springs, tweens, the declared transitions and their controllers.
pub use riode_core::anim;
/// `AppConfig`, the extension trait and the overlay painter a host plugs in.
pub use riode_core::app;
/// Geometry, paint, text and colour primitives — the vocabulary a prop takes.
pub use riode_core::foundation;
/// Keys, pointers, gestures, hit-testing and the propagation they carry.
pub use riode_core::input;
/// The two layout verbs an app writes — `transaction(…)` for one landing window,
/// `forget(&r)` so a box arrives instead of gliding. The passes behind them are
/// crate-private in core; this module is two names wide.
pub use riode_core::layout;
/// Signals, effects, tasks and the ambient runtime they borrow.
pub use riode_core::reactive;
/// The backend seam: `BackendError` and the damage tiles an engine rasterizes.
pub use riode_core::render;
/// `Engine`, its frame report and the diagnostics a host reads.
pub use riode_core::runtime;
/// The compiled scene a backend draws — chunks, stacking, paint records.
pub use riode_core::scene;
/// The retained tree: layout nodes, dirty flags, and the leaf `Primitive` trait.
pub use riode_core::tree;
/// The dev loop's code swap. Absent without the feature, so a build that cannot
/// swap code has no path to compile (`roadmap/audit.md` H4, step 2).
#[cfg(feature = "hot-reload")]
pub use riode_core::hot_reload;

/// The authoring macros core exports at its root, named one by one: a glob would
/// carry a new macro into every app without this file deciding to.
pub use riode_core::{
    impl_chain_group_prop, impl_from_string_via_str, impl_shape_group_prop,
    impl_value_from_number, parse_string_enum, use_signal,
};
/// The `define_hot_ui!` surface travels with the feature that owns it.
#[cfg(feature = "hot-reload")]
pub use riode_core::define_hot_ui;
/// Hidden runtime-contract re-export used by generated macro paths — the nine
/// types `view!` names, which are not app API and are not doc'd as such.
#[doc(hidden)]
pub use riode_core::__contract;

// The one text module at last: `riode::text` IS the elements module (builder
// + shaping stack + selection math). The engine core holds no text at all.
pub use riode_primitives::text;
pub use riode_primitives::{g, group};
// One door per tag family, gated by the flag that ships it (`roadmap/crate.md`, C9): the name is
// `riode::svg` when the build has `<svg>` and does not exist when it does not, which is what a
// caller of an absent tag should see.
#[cfg(feature = "svg")]
pub use riode_primitives::svg;
#[cfg(feature = "vec")]
pub use riode_primitives::{vec, vector};
// A clip in a box: the tag, the hook that owns a player, and the seam an app installs its decoder
// backend through. Gated, so a build that shows no video has no path to decode one.
#[cfg(feature = "video")]
pub use riode_primitives::video;
#[cfg(feature = "video")]
pub use riode_primitives::{media, use_video, VideoError, VideoPlayer, VideoSource};
// The call-site grammar macros. Every one of them parses its literal with the
// same `riode-grammar` parser the matching `view!` attribute uses at startup, so
// a typo is a build error here rather than a panic in the app.
pub use riode_primitives_macros::{drag, glyph_shadow, transition};
/// `filter!("saturate 0.5, grayscale")` — a `ColorMatrix`, parsed while compiling.
///
/// Documented in full at [`grammar::filter`].
pub use riode_primitives_macros::filter;
// The drag spec and the node it binds to: `drag!("…")` builds the value,
// `.bind()` claims this node's slots for it. The spec is also `FromStr`, for
// data that only exists at run time.
pub use riode_primitives::{DragAxis, DragSpec, DragValue};
// The client-side input layer is `riode_primitives::input` — focus, tab order, key routing — and it
// is *not* re-exported at `riode::input`: that name is core's event vocabulary (`Handler`,
// `KeyEvent`, `CursorIcon`), and one name with two meanings is the thing this crate exists to
// prevent. An app that wants focus handling depends on `riode-primitives` and says so.
/// The accessibility bridge's platform half: [`atspi_host`], the extension that serves the tree an
/// app declares to AT-SPI clients, and the [`AtspiHost`] under it. Present only with the `a11y`
/// feature, so a build that cannot open a session bus has no path to compile; `riode::a11y` (core's
/// record vocabulary) stays the declaration surface either way.
#[cfg(feature = "a11y")]
pub use riode_core::a11y::{atspi_host, AtspiHost};
pub use riode_primitives_macros::bake_src;
/// The asset macros the lowering emits by absolute path: a document for `<svg>`, and a bitmap for
/// every leaf that draws pixels. Both read the file while compiling and ship it as data.
pub use riode_primitives_macros::{include_image, include_svg};
/// `#[derive(Props)]` — a component's own attribute record, one field per attribute.
///
/// `#[prop(grammar = …)]` on a field names the string form it parses; a single ident is one of
/// the framework grammars, any path with a `::` is a macro the record's author wrote.
pub use riode_primitives_macros::Props;
pub mod dev;

pub use crate::bundle_props::GroupPaintProps;
/// The paint vocabulary: the values `fill=`, `stroke=`, `shadow=`, `mask=`, `filter=`, `shape=`
/// and `blend=` take, built by hand instead of parsed from a grammar string. It lives here because
/// the crate those values are defined in is the macro's hidden path, not app surface.
pub mod paint;
// T5.6: the positional passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_primitives::group::GroupPositionProps;
// T5.7: the paint-marker passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_primitives::group::GroupMarkerProps;
// The child-flow passthrough bundle a component spreads onto its own `<col>`/`<row>`.
pub use riode_primitives::group::GroupFlowProps;

/// The devtools inspector — `devtools`' payload, not a second crate to install: an app turns the
/// feature on and registers `inspector::Inspector` as an `app` extension. Absent without the
/// feature, so a shipped build has no overlay path to compile.
#[cfg(feature = "devtools")]
pub use riode_inspector as inspector;

/// Hidden runtime-contract re-export used by generated primitive macro paths.
///
/// An app links the facade, not the vocabulary, so generated code that addresses
/// `::riode_primitives` lands here instead.
#[doc(hidden)]
pub use riode_primitives as __primitives;

/// Application configuration namespace that installs the text runtime bootstrap.
///
/// The returned core builder keeps its full fluent API; the facade-owned hook loads configured
/// fonts (or the embedded default) immediately before the first root build.
pub struct App;

mod bundle_props;
/// The socket half of a remote picture: `fetch_image`, `Fetch` and the transport seam.
#[cfg(feature = "image-remote")]
mod image_remote;

/// Application-facing raster-image elements, their asset loader, and the remote door.
///
/// The halves are the same thing downstream: a baked asset and a fetched picture are both an
/// `ImageSource`, so `<img src=…>` does not care which one it was handed. What differs is where the
/// bytes came from and what bounded them — `load_asset` reads what maio baked, and `fetch_image`
/// downloads under `ImageLimits` (a transfer cap and two decode caps), because a URL is peer input
/// and a picture header can claim 40000².
///
/// Only the *fetch* is this crate's, and only with the `image-remote` feature: the vocabulary
/// decodes the bytes it is handed and links no transport, so a peer crate that takes
/// `riode-primitives` cannot inherit a network. An app that wants network pictures asks for the
/// feature once and writes the same path either way.
pub mod image {
    pub use riode_primitives::image::*;
    #[cfg(feature = "image-remote")]
    pub use crate::image_remote::{fetch_image, fetch_image_with, Fetch};
}

pub use image as img;

impl App {
    /// Creates the facade's core application builder and installs text-font setup.
    pub fn config() -> app::AppConfig {
        app::AppConfig::new().before_run(|config| {
            // The platform's fonts come first: an application's text belongs to the machine it
            // renders on, and the bundled face is the fallback for a machine with none. An app that
            // must reproduce on any host — a benchmark — turns that off and gets only the declared
            // faces (or the embedded default when it declares none).
            if config.uses_system_fonts() {
                text::use_system_fonts();
            }
            if config.fonts().is_empty() {
                // Under a name the docs and the views spell: the face's own table says
                // "Inter Variable", and nobody writes that.
                text::load_font_named("Inter", text::DEFAULT_FONT);
            } else {
                for (name, bytes) in config.fonts() {
                    text::load_font_named(name, bytes);
                }
            }
        })
    }
}

/// The grammar namespace (T6.3): every build-time literal grammar the
/// framework ships, under one addressable path. `#[prop(grammar = …)]` on a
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
/// Each item's doc states six things, because they are the six questions a
/// change to a grammar starts with: **the vocabulary** it accepts, **the value**
/// it lowers to, **where the parser lives**, **its error policy**, **its run-time
/// twin** for a string that only exists at process start, and **the Rust
/// equivalent** for a value built by hand. The parser is always in
/// `riode-grammar`; the macro crate owns only the span.
pub mod grammar {
    /// The `fill` grammar — `paint`.
    ///
    /// - Vocabulary: a colour word (`transparent`, `black`, `white`, `red`, `green`, `blue`) or a
    ///   hex value (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`), `linear-gradient(<angle>, <stop>, …)`
    ///   (`<angle>` is `<n>deg` or `to top`/`right`/`bottom`/`left`; a stop is a colour, or a
    ///   position and a colour in either order), `radial-gradient([circle] <radius> at <x> <y>,
    ///   <stop>, …)`, or a top-level-comma list of those materials.
    /// - Value: a `Color` for one flat material, a `Gradient` for one gradient, a `Paint::List` for
    ///   a list — all three convert into `Paint`.
    /// - Parser: `riode_primitives_grammar::paint`, rendered by `riode-primitives-macros`' `value_parser::paint`.
    /// - Errors: a span error at the literal, naming the prop and the token.
    /// - Run-time twin: `Paint::from_str` (the whole grammar) and `Color::from_str` (a flat colour).
    /// - Rust equivalent: `Paint::Solid(color)`, `Gradient::linear(deg, [(t, color), …])`.
    pub use riode_primitives::group::syntax::fill::__prop as paint;
    /// The `shadow` grammar.
    ///
    /// - Vocabulary: `[inset] <x> <y> <blur> [<spread>] [<colour>]`, Material's one-number
    ///   elevation, `none`, or layers separated by top-level commas (lengths only after the first).
    /// - Value: `Shadow`.
    /// - Parser: `riode_primitives_grammar::shadow`, rendered by `value_parser::shadow`.
    /// - Errors: a span error naming the prop and the layer.
    /// - Run-time twin: `Shadow::from_str`.
    /// - Rust equivalent: `Shadow::web_like(x, y, blur, spread, color).add_layer(…)`.
    pub use riode_primitives::group::syntax::shadow::__prop as shadow;
    /// The `filter` grammar.
    ///
    /// - Vocabulary: `saturate n`, `grayscale`, `brightness n`, `contrast n`, `invert n`,
    ///   `hue-rotate ndeg`, `none` — comma-chained, applied left to right.
    /// - Value: `ColorMatrix`, one composed matrix per member.
    /// - Parser: `riode_primitives_grammar::filter`, rendered by `value_parser::filter`.
    /// - Errors: a span error naming the function and the argument it wanted.
    /// - Run-time twin: `ColorMatrix::from_str`.
    /// - Rust equivalent: `ColorMatrix::saturate(0.5).compose(&ColorMatrix::grayscale())`.
    pub use ::riode_primitives_macros::filter;
    /// The `stroke` grammar.
    ///
    /// - Vocabulary: `<width> [<colour>]` — the width takes a `px` suffix, the colour is any colour
    ///   spelling, and no colour means black.
    /// - Value: a `(f32, Color)` pair.
    /// - Parser: `riode_primitives_grammar::stroke`, rendered by `value_parser::paint::parse_stroke`.
    /// - Errors: a span error naming the prop, and pointing a third token at `outline`.
    /// - Run-time twin: `Stroke::from_str`.
    /// - Rust equivalent: `Stroke::new(1.0, color)` — the same stage, built by hand.
    pub use riode_primitives::group::syntax::stroke::__prop as stroke;
    /// The `outline` grammar.
    ///
    /// - Vocabulary: `<width> <colour> [<gap>]` — the colour is required, the gap defaults to `0`
    ///   so the ring sits on the box's edge.
    /// - Value: a `(f32, Color, f32)` triple.
    /// - Parser: `riode_primitives_grammar::stroke`'s outset half, rendered by `value_parser::paint::parse_outline`.
    /// - Errors: a span error naming the prop and the missing colour.
    /// - Run-time twin: `OutsetStroke::from_str`.
    /// - Rust equivalent: `OutsetStroke::new(2.0, accent, 2.0)`.
    pub use riode_primitives::group::syntax::outline::__prop as outline;
    /// The `shape` grammar.
    ///
    /// - Vocabulary: `rect`, `rounded r`, `rounded tl tr br bl`, `squircle r [exponent]`.
    /// - Value: a `ShapeContainer`.
    /// - Parser: `riode_grammar::geometry`, rendered by `value_parser::geometry::parse_shape`.
    /// - Errors: a span error naming the word it wanted; `skew` and any unknown word are refused by
    ///   name rather than parsed as something else.
    /// - Run-time twin: `primitives::shapes::Shape::parse`.
    /// - Rust equivalent: `Shape::rounded(r)`, `Shape::corners(tl, tr, br, bl)`,
    ///   `Shape::superellipse(r, e)`.
    pub use riode_primitives::group::syntax::shape::__prop as shape;
    /// The `mask` grammar.
    ///
    /// - Vocabulary: terms over `box(r[, feather])`, `ellipse([feather])` and
    ///   `band(angle, width[, feather])`, combined left to right with `plus` (`union`), `and`
    ///   (`intersect`) or `minus` (`subtract`).
    /// - Value: `Mask`.
    /// - Parser: `riode_primitives_grammar::mask`, rendered by `value_parser::mask_expr`.
    /// - Errors: a span error naming the shape and its arity.
    /// - Run-time twin: `primitives::parse_mask`.
    /// - Rust equivalent: `Mask::new(MaskBox::new(24.0)).subtract(MaskBand::new(45.0, 40.0))`.
    pub use riode_primitives::group::syntax::mask::__prop as mask;
    /// The `transform` grammar.
    ///
    /// - Vocabulary: `translate x [y]`, `scale s [sy]`, `rotate deg` — ops applied left to right,
    ///   so the last one is the outer matrix. Every length takes a `px` suffix.
    /// - Value: `Transform`.
    /// - Parser: `riode_grammar::geometry`, rendered by `value_parser::geometry::parse_transform_list`.
    /// - Errors: a span error naming the op; `skew` is refused because the matrix has none.
    /// - Run-time twin: `Transform::from_str`.
    /// - Rust equivalent: `Transform::from_scale(1.2, 1.2).multiply(&Transform::from_translation(4.0, 8.0))`.
    pub use riode_primitives::group::syntax::transform::__prop as transform;
    /// The `size` grammar — `w` and `h`.
    ///
    /// - Vocabulary: `fill` (`stretch`), `fit`, `fold` (`fill-min`), a pixel value with an optional
    ///   `px`, a percentage, or `vw`/`vh`/`vmin`/`vmax`. Every unit stores a ratio.
    /// - Value: `Size`.
    /// - Parser: `riode_grammar::sizing`, rendered by `value_parser::layout::parse_size`.
    /// - Errors: a span error naming the prop and the vocabulary.
    /// - Run-time twin: `Size::from_str`.
    /// - Rust equivalent: `Size::Fixed(240.0)`, `Size::Vmin(0.8)`, `Size::fill()`.
    pub use riode_primitives::group::syntax::sizing::__prop as sizing;
}

/// The grammar macros at the crate root, where a call site reads them.
///
/// `fill!` is the grammar named `paint` inside [`grammar`](self::grammar) —
/// `fill` is what the attribute is called, so it is what the macro is called.
///
/// Only the grammars with more than one part to order earn a macro: `shadow`,
/// `fill`, `stroke`, `outline`, `shape`, `mask`, `transform`, plus `filter` and
/// `glyph_shadow`, whose lists and layers are the reason a string form exists.
/// A prop whose string form is one word or one number is spelled as its value
/// (`CursorIcon::Grab`, `8.0`) — a macro there renames a constant instead of
/// shortening a grammar.
///
/// `filter!` and `glyph_shadow!` are proc macros like `transition!`, not
/// re-exports of a `syntax` wrapper, because neither prop has a string setter to
/// wrap: their literals lower straight to a value (`ColorMatrix`,
/// `GlyphShadow`) that the typed prop accepts.
///
/// Each macro's vocabulary, value, parser path, error policy, run-time twin and
/// hand-built equivalent are stated once, on its item inside [`grammar`]; these
/// re-exports keep the same docs so a call site reads the same six lines.
pub use grammar::paint as fill;
/// `shadow!("0pt 8pt 24pt #00000066")` — a `Shadow`, parsed while compiling.
pub use grammar::shadow;
/// `stroke!("1 #FFFFFF11")` — a `(width, colour)` pair, parsed while compiling.
pub use grammar::stroke;
/// `outline!("2 #00000066")` — a `(width, colour, offset)` triple.
pub use grammar::outline;
/// `shape!("squircle 12pt 2.4")` — a `ShapeContainer`, parsed while compiling.
pub use grammar::shape;
/// `mask!("box(24) minus band(45, 40)")` — a `Mask`, parsed while compiling.
pub use grammar::mask;
/// `sizing!("100vw")` — a `Size`, parsed while compiling.
pub use grammar::sizing;
/// `transform!("translate 0pt 4pt rotate 2")` — a `Transform`, parsed while compiling.
pub use grammar::transform;
pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_primitives::group::GroupElement;
}

pub mod prelude;
