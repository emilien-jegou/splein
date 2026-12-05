// Responsibility: Application facade joining core runtime, built-in elements, and client integrations.

// The `view!` macro emits absolute `::riode::…` paths; this crate *is* `riode`, so it
// needs the name to resolve to itself when it expands its own elements.
extern crate self as riode;

pub use riode_core::*;
// The one text module at last: `riode::text` IS the elements module (builder
// + shaping stack + selection math). The engine core holds no text at all.
pub use riode_elements::text;
pub use riode_elements::{g, group, svg};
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
/// `#[props]` bundle field or a `#[component]` argument names a module here
/// (or a full custom macro path); `view!` lowers string literals through
/// them at macro expansion.
pub mod grammar {
    pub use riode_elements::group::syntax::fill::__prop as paint;
    pub use riode_elements::group::syntax::shadow::__prop as shadow;
    pub use riode_elements::group::syntax::stroke::__prop as stroke;
    pub use riode_elements::group::syntax::outline::__prop as outline;
    pub use riode_elements::group::syntax::shape::__prop as shape;
    pub use riode_elements::group::syntax::mask::__prop as mask;
    pub use riode_elements::group::syntax::transform::__prop as transform;
    pub use riode_elements::group::syntax::blend::__prop as blend;
    pub use riode_elements::group::syntax::rounded::__prop as rounded;
}

pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_elements::group::GroupElement;
}

pub mod prelude;
