// Responsibility: Application facade joining core runtime, built-in elements, and client integrations.

pub use riode_core::*;
// The one text module at last: `riode::text` IS the elements module (builder
// + shaping stack + selection math). The engine core holds no text at all.
pub use riode_elements::text;
pub use riode_elements::{g, group, svg};
// The client-side input layer: focus, tab order, key routing. A plugin over the engine, not
// part of it — re-exported here so a demo reaches it through the one name it already uses.
pub use riode_input;
pub use riode_elements_macros::bake_src;
pub use crate::bundle_props::GroupPaintProps;
// T5.6: the positional passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_elements::group::GroupPositionProps;
// T5.7: the paint-marker passthrough bundle a component takes and spreads onto
// its own box.
pub use riode_elements::group::GroupMarkerProps;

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

pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_elements::group::GroupElement;
}

pub mod prelude;
