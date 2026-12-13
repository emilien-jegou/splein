// Responsibility: Facade of riode-toolkit-svg — one function that turns markup an app received at run time into a raster.

//! SVG that arrives while the app is running.
//!
//! `<svg>` is a *build-time* tag: the macro crate parses the markup it is given and bakes the pixels
//! into the binary. That is the right answer for an icon set, and the wrong one for an icon served by
//! an API or a logo a user uploaded — those are not known when the crate compiles.
//!
//! This crate is the run-time half, and it is deliberately not a tag. [`rasterize`] returns an
//! [`ImageSource`], which is what `<image src=…>` already takes, so nothing new enters the DSL and
//! nothing about `<image>`'s contract changes: it still holds one frame of premultiplied RGBA8.
//!
//! Why a toolkit crate rather than a feature on the primitives: the primitives crate is the paint
//! vocabulary, and it compiles no rasterizer on purpose (`.agents/skills/riode-architecture.md`). An
//! app opts into this crate the way it opts into any other toolkit.
//!
//! ```rust,no_run
//! use riode_toolkit_svg::rasterize;
//!
//! fn main() {
//!     // The bytes of an icon the API just delivered.
//!     let markup = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
//!         <circle cx="12" cy="12" r="10" fill="#4ade80"/>
//!     </svg>"##;
//!     let logo = rasterize(markup, (48, 48)).expect("a well-formed icon");
//!     // <image src={logo} w=24 h=24 fit="contain" />
//!     let _ = logo;
//! }
//! ```

mod raster;

pub use raster::{rasterize, rasterize_with, SvgError, SvgLimits};
