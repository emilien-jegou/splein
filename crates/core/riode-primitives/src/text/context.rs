// Single responsibility: The shaping facade — cache-orchestrated Parley
// shaping and inline-width probes. The raster half lives with the renderers
// (`riode-engine-wgpu::glyph`); this side produces [`TextLayout`]s whose
// embedded [`GlyphRun`] is what the scene command carries.

use parking_lot::Mutex;
use std::sync::Arc;

use riode_core::foundation::Constraints;

use crate::text::cache::ShapedTextCache;
use crate::text::config::{TextConfig, TextShapeParams};
use crate::text::engine::ParleyEngine;
use crate::text::layout::TextLayout;

/// Width tolerance for nearby reuse, in 1/16px quanta (±0.5px).
const NEARBY_TOLERANCE_QUANTA: u32 = 8;

/// Retained shaping context: font loading, Parley engine, and the shaped
/// layout cache.
#[derive(Clone)]
pub struct TextContext {
    pub(crate) engine: ParleyEngine,
    cache: ShapedTextCache,
    pub(crate) font_blobs: Arc<Mutex<Vec<Arc<Vec<u8>>>>>,
}

impl TextContext {
    /// Constructs a clean shaping context with an empty font database.
    pub fn new() -> Self {
        let engine = ParleyEngine::new();
        let font_blobs = Arc::clone(&engine.font_blobs);
        Self {
            engine,
            cache: ShapedTextCache::new(),
            font_blobs,
        }
    }

    /// Loads font bytes into the context and retains the binary handle for
    /// the engines (the [`GlyphRun`](riode_core::scene::GlyphRun) carries the
    /// same `Arc` out to the renderers).
    pub fn load_font(&self, bytes: &[u8]) {
        self.load_font_inner(bytes, None);
    }

    /// [`load_font`](Self::load_font), with a family name the call site declares:
    /// `font-family="<name>"` then selects this face, in addition to the name the
    /// face's own `name` table carries.
    pub fn load_font_named(&self, name: &str, bytes: &[u8]) {
        self.load_font_inner(bytes, Some(name));
    }

    fn load_font_inner(&self, bytes: &[u8], name: Option<&str>) {
        let blob = Arc::new(bytes.to_vec());
        let index = {
            let mut blobs = self.font_blobs.lock();
            let index = blobs.len();
            blobs.push(Arc::clone(&blob));
            index
        };
        self.engine.load_font_blob_as(blob, index, name);
        // A shaped layout's key names the style it was shaped under, not the face those settings
        // resolved to, so a face that arrives after its name has been shaped would be served the old
        // one's layout. Loading is how the database changes, so loading is where the derived layouts
        // go; a re-shape is the only cost, and it is what a font change has to pay to be visible.
        self.cache.clear();
    }

    /// Loads a font file from disk into the database.
    pub fn load_font_file(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        let bytes = std::fs::read(path)?;
        self.load_font(&bytes);
        Ok(())
    }

    /// Accesses retained raw font binary data by registration index.
    pub fn font_data(&self, index: usize) -> Option<Arc<Vec<u8>>> {
        self.font_blobs.lock().get(index).cloned()
    }

    /// Shapes a text string into a multi-line layout under given constraints.
    ///
    /// `resize_window` carries the viewport-resize hint from the leaf's
    /// measure context: while it holds, misses reuse a nearby width instead
    /// of cold-shaping every 1/16px bucket the drag crosses. Nearby hits are
    /// not stored (the cache stays exact); on release the hint expires and
    /// misses shape precisely.
    pub fn shape(&self, params: TextShapeParams, resize_window: bool) -> Arc<TextLayout> {
        let _probe = riode_core::runtime::semantic_probe(riode_core::runtime::Marker::TextCache);
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("TextContext::shape").entered());
        // The key_map sweep ages against this per-shape tick: an idle phase
        // with no shape calls freezes the clock (cached layouts keep their
        // keys valid); the next burst sweeps.
        #[cfg(feature = "text-runtime")]
        crate::text::engine::tick_key_epoch();
        if let Some(cached) = self.cache.get(&params) {
            return cached;
        }
        if resize_window {
            if let Some(near) = self.cache.get_nearby(&params, NEARBY_TOLERANCE_QUANTA) {
                return near;
            }
        }
        let layout = Arc::new(self.engine.shape(params));
        self.cache.store(&params, Arc::clone(&layout));
        layout
    }

    /// Shapes text directly from configuration specification under layout constraints.
    pub fn shape_config(
        &self,
        config: &TextConfig,
        constraints: Constraints,
        resize_window: bool,
    ) -> Arc<TextLayout> {
        let _span = riode_core::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("TextContext::shape_config").entered());
        self.shape(
            TextShapeParams::of(config, constraints),
            resize_window,
        )
    }

    /// Widest unbreakable segment of a run: its min-content inline size, i.e. CSS `min-width: auto`.
    ///
    /// Computed from the unbounded layout, which `Size::Fit` text already shapes and caches, so
    /// measuring the floor costs no extra shaping pass. A `NoWrap` run cannot break at all,
    /// so its floor is its full (max-content) width.
    pub fn min_inline_width(&self, config: &TextConfig, resize_window: bool) -> f32 {
        let layout = self.shape_config(config, Constraints::UNCONSTRAINED, resize_window);
        if config.wrap.is_nowrap() {
            return layout.total_size.width.get();
        }
        crate::text::min_content::min_inline_width(&config.content, &layout.lines)
    }

    /// Full single-line width of a run: its max-content inline size.
    ///
    /// Same unbounded cached layout as [`Self::min_inline_width`]; no extra shaping.
    pub fn max_inline_width(&self, config: &TextConfig, resize_window: bool) -> f32 {
        let layout = self.shape_config(config, Constraints::UNCONSTRAINED, resize_window);
        crate::text::min_content::max_inline_width(&layout.lines)
    }
}

impl Default for TextContext {
    fn default() -> Self {
        Self::new()
    }
}
