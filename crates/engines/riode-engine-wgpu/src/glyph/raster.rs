// Single responsibility: CPU glyph rasterization for the GPU path — swash
// rendering with analytic-exact coverage, on explicit run data.
//
// This is the pixel half of what used to be `TextContext`: the shaping stack
// (elements) produces a `GlyphRun`; this rasterizer consumes the run's font
// references directly — no contract trait, no staked keys, no process global.
//
// Policies preserved verbatim from the context split:
// - outlines rasterize HINTED at or below [`SMALL_TEXT_HINT_CUTOFF_PX`],
//   linear above (swash's hinter preserves linear metrics, so hints never
//   snap advances);
// - the EXACT path flattens outlines and integrates exact coverage at
//   (qx/4, qy/{GLYPH_QUANTA_Y}) via [`analytic`], falling back to swash phase
//   bitmaps for non-analyzable glyphs (color, bitmap strikes, oversized);
// - CFF stem darkening is opt-in (see `analytic`).

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use rustc_hash::FxHasher;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};

use riode::scene::glyph::{FontData, FontRef};

pub(crate) use riode::scene::snap::{quantize_y, GLYPH_QUANTA_Y};

use super::analytic;
use super::glyph_cache::{
    CachedBitmap, GlyphBitmapCache, GlyphCacheBudget, GlyphCacheStats,
};

/// Rasterized pixel buffer and metrics for an individual glyph.
pub(crate) struct GlyphBitmap<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

/// Font size at or below which outlines rasterize hinted (grid-fit stems
/// carry small UI text; display type stays smooth).
pub(crate) const SMALL_TEXT_HINT_CUTOFF_PX: f32 = 16.0;

/// Layout size cap for the opt-in CFF stem-darkening pass.
pub(crate) const STEM_DARKENING_MAX_PX: f32 = 14.0;

/// Raster size quantum: 1/64px, as raw bits for cache identity.
///
/// Exact float sizes would mint a distinct bitmap per animation frame and
/// flip hinting on/off as sizes jitter across the cutoff. Coverage is
/// size-sensitive so the quantum is finer than the shape cache's 1/16px,
/// but 1/64px (0.016px) is far below visibility. Advances and positions
/// keep full precision — only the raster identity is quantized.
pub(crate) fn raster_size_bits(size: f32) -> u32 {
    if !size.is_finite() || size <= 0.0 {
        return size.to_bits();
    }
    ((size * 64.0).round() / 64.0).to_bits()
}

/// Quantizes a device scale factor for raster-size identity.
pub(crate) fn quantize_raster_scale(scale: f32) -> f32 {
    if !scale.is_finite() || scale <= 0.0 {
        return 1.0;
    }
    (scale * 16.0).round() / 16.0
}

/// Tags mixed into cache keys so the slot families (analytic exact, hinted,
/// phase bitmap) can never collide.
const ANALYTIC_TAG: u64 = 0x616E616C79746963;

/// Retained glyph rasterizer: the swash scale context plus the bitmap cache.
pub(crate) struct GlyphRasterizer {
    scaler: Mutex<ScaleContext>,
    bitmaps: GlyphBitmapCache,
    /// Font backing stores whose allocation identity is baked into cache and
    /// atlas keys. Retaining them prevents a dropped/reloaded font from
    /// reusing a pointer and serving another font's cached glyphs.
    retained_fonts: Mutex<Vec<Arc<FontData>>>,
}

impl GlyphRasterizer {
    pub(crate) fn new() -> Self {
        Self::with_budget(GlyphCacheBudget::default())
    }

    /// A rasterizer under an explicit bitmap budget. A `min == max` budget
    /// pins the cap (deterministic/embedded targets).
    pub(crate) fn with_budget(budget: GlyphCacheBudget) -> Self {
        Self {
            scaler: Mutex::new(ScaleContext::new()),
            bitmaps: GlyphBitmapCache::with_budget(budget),
            retained_fonts: Mutex::new(Vec::new()),
        }
    }

    /// Keeps `font`'s backing bytes alive for the lifetime of this rasterizer,
    /// so pointer-based cache keys can never be reused by another font.
    fn retain_font(&self, font: &FontRef) {
        let bytes = Arc::as_ptr(&font.data.bytes) as usize;
        let mut fonts = self
            .retained_fonts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !fonts
            .iter()
            .any(|retained| Arc::as_ptr(&retained.bytes) as usize == bytes)
        {
            fonts.push(Arc::clone(&font.data));
        }
    }

    /// Overrides the bitmap budget on an existing rasterizer.
    pub(crate) fn set_budget(&mut self, budget: GlyphCacheBudget) {
        self.bitmaps = GlyphBitmapCache::with_budget(budget);
    }

    /// Telemetry snapshot of the bitmap cache.
    pub(crate) fn cache_stats(&self) -> GlyphCacheStats {
        self.bitmaps.stats()
    }

    /// The atlas slot base for a glyph: (font identity, glyph id, size
    /// quantum, coords) — the same discriminator the raster cache uses,
    /// before the subpixel phase. Engines key their atlases on this plus
    /// the phase and quantized scale.
    pub(crate) fn atlas_key(font: &FontRef, glyph_id: u32, size: f32) -> GlyphKey {
        GlyphKey(Self::base_key(font, glyph_id, raster_size_bits(size)))
    }

    /// Rasterizes one glyph with the analytic exact-coverage path at a
    /// subpixel position and device scale, invoking the consumer closure
    /// with bitmap data (metrics in scaled px; divide by
    /// `quantize_raster_scale(scale)` to recover layout units).
    ///
    /// `size` is the LAYOUT font size (full precision); the raster identity
    /// quantizes it to 1/64px. The caller integer-places the result against
    /// its own quantum split (see the emit site), so residual placement
    /// error is bounded by the quanta with no coverage smoothing.
    ///
    /// Glyphs with no scalable outline (bitmap-emoji strikes), color
    /// outlines, or outlines larger than the analytic cap fall back to the
    /// swash phase path at the matching phase, so behavior is total.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn raster_exact_scaled<R>(
        &self,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        qx: u8,
        qy: u8,
        scale: f32,
        f: impl FnOnce(Option<GlyphBitmap<'_>>) -> R,
    ) -> R {
        let _probe = riode::runtime::semantic_probe(riode::runtime::Marker::GlyphRaster);
        self.retain_font(font);
        let sq = quantize_raster_scale(scale);
        let (qx, qy) = Self::normalize_quanta(qx, qy);
        let size_bits = raster_size_bits(size);
        let base = Self::base_key(font, glyph_id, size_bits);
        let cache_key = Self::exact_cache_key(base, qx, qy, (sq != 1.0).then_some(sq));
        self.raster_exact_inner(cache_key, font, glyph_id, size, size_bits, qx, qy, sq, f)
    }

    /// Total fallback for non-analytic glyphs (bitmap-emoji strikes, color
    /// outlines, oversized outlines): the swash phase path at the matching
    /// phase, at the same raster scale as the caller.
    #[allow(clippy::too_many_arguments)]
    fn raster_fallback<R>(
        &self,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        size_bits: u32,
        fallback_phase: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap<'_>>) -> R,
    ) -> R {
        let base = Self::base_key(font, glyph_id, size_bits);
        let (cache_key, phase) = if size_mul == 1.0 {
            (GlyphKey(base), fallback_phase)
        } else {
            let mut h = FxHasher::default();
            base.hash(&mut h);
            ((size_mul * 16.0).round() as u16).hash(&mut h);
            (GlyphKey(h.finish()), fallback_phase)
        };
        self.raster_phase_inner(
            cache_key, font, glyph_id, size, size_bits, phase, size_mul, f,
        )
    }

    /// Phase-bitmap rasterization (also the final fallback): swash renders
    /// at phase bins; the caller interpolates the remainder.
    #[allow(clippy::too_many_arguments)]
    fn raster_phase_inner<R>(
        &self,
        cache_key: GlyphKey,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        size_bits: u32,
        phase: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap<'_>>) -> R,
    ) -> R {
        // 2 bits of X phase, `GLYPH_QUANTA_Y` worth of Y above them;
        // out-of-range callers wrap instead of panicking. Normalize once so
        // cache, render, and store agree.
        let phase = phase & 0x1F;
        let (px, py) = (phase & 3, (phase >> 2) & (GLYPH_QUANTA_Y - 1));
        if let Some(cached) = self.bitmaps.get(&cache_key, phase) {
            return f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            }));
        }

        let rendered = self.render_swash(
            font,
            glyph_id,
            size * size_mul,
            size_bits,
            px,
            py,
            &[
                Source::ColorOutline(0),
                Source::ColorBitmap(StrikeWith::BestFit),
                Source::Outline,
            ],
        );
        let image = match rendered {
            Some(img) => img,
            None => {
                self.bitmaps.note_miss();
                return f(None);
            }
        };

        // Grayscale coverage reaches the blit path; anything else (color
        // outlines/bitmaps carry RGBA payloads the compositor cannot consume,
        // empty glyphs carry no ink) is cached as an empty entry so the hot
        // space key never pays for a repeated failed render.
        let (bitmap, fallback) = match &image {
            img if img.content == swash::scale::image::Content::Mask => (
                CachedBitmap::new(
                    img.placement.left,
                    img.placement.top,
                    img.placement.width,
                    img.placement.height,
                    img.data.clone(),
                ),
                true,
            ),
            _ => (CachedBitmap::new(0, 0, 0, 0, Vec::new()), false),
        };
        self.bitmaps.store(cache_key, phase, bitmap);
        // Borrow back out of the cache so hit and miss paths hand the closure
        // identically-owned data. Oversized entries bypass the cache: fall
        // back to the freshly rendered image itself.
        match self.bitmaps.get(&cache_key, phase) {
            Some(cached) => f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            })),
            None if fallback => f(Some(GlyphBitmap {
                left: image.placement.left,
                top: image.placement.top,
                width: image.placement.width,
                height: image.placement.height,
                data: &image.data,
            })),
            None => {
                self.bitmaps.note_miss();
                f(None)
            }
        }
    }

    /// The analytic exact path body: outline extraction (scaler lock held),
    /// then lock-free coverage integration, optional opt-in CFF stem
    /// darkening, cache store, and closure hand-off.
    #[allow(clippy::too_many_arguments)]
    fn raster_exact_inner<R>(
        &self,
        cache_key: GlyphKey,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        size_bits: u32,
        qx: u8,
        qy: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap<'_>>) -> R,
    ) -> R {
        if let Some(cached) = self.bitmaps.get(&cache_key, 0) {
            return f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            }));
        }
        // Exact-phase fallback for non-analytic glyphs: the legacy phase
        // packs X quarters (low 2 bits) and Y bins above them, so the
        // asymmetric quanta map exactly with no coarsening.
        let fallback_phase = (qx & 3) | ((qy & (GLYPH_QUANTA_Y - 1)) << 2);

        // Outline extraction holds the scaler lock; the (expensive)
        // coverage integration below runs lock-free on the owned outline.
        let outline = {
            let _span =
                tracing::info_span!("Raster::GlyphOutline", size = size * size_mul).entered();
            let mut scaler = self.scaler.lock().unwrap();
            let Some(sfont) =
                swash::FontRef::from_index(&font.data.bytes, font.data.index as usize)
            else {
                drop(scaler);
                self.bitmaps.note_miss();
                return f(None);
            };
            let mut context = scaler
                .builder(sfont)
                .size(size * size_mul)
                // The original compared the SCALED (physical) size against
                // the cutoff; keep that exactly.
                .hint(size * size_mul <= SMALL_TEXT_HINT_CUTOFF_PX)
                .normalized_coords(font.coords.iter().copied())
                .build();
            let outline = if context.has_outlines() {
                context.scale_outline(glyph_id as u16)
            } else {
                None
            };
            drop(scaler);
            outline
        };
        let Some(outline) = outline else {
            return self.raster_fallback(
                font,
                glyph_id,
                size,
                size_bits,
                fallback_phase,
                size_mul,
                f,
            );
        };
        if outline.is_color() || outline.is_empty() {
            return self.raster_fallback(
                font,
                glyph_id,
                size,
                size_bits,
                fallback_phase,
                size_mul,
                f,
            );
        }
        // Oversized outlines bypass the analytic path (bounded work per
        // miss): the swash bitmap path handles them, including its own
        // oversized-bypass convention.
        let bounds = outline.bounds();
        if bounds.width() > 512.0 || bounds.height() > 512.0 {
            return self.raster_fallback(
                font,
                glyph_id,
                size,
                size_bits,
                fallback_phase,
                size_mul,
                f,
            );
        }
        // Translation lives in scaled-path units: X quarters, Y
        // `GLYPH_QUANTA_Y` bins (shared asymmetric-quanta policy — see the
        // terra key derivation).
        let (tx, ty) = (qx as f32 * 0.25, qy as f32 / GLYPH_QUANTA_Y as f32);
        let mut acc = analytic::AnalyticBitmap::empty();
        let mut first = true;
        {
            let _span = tracing::info_span!(
                "Raster::GlyphIntegrate",
                layers = outline.len(),
                qx = qx,
                qy = qy
            )
            .entered();
            for i in 0..outline.len() {
                let Some(layer) = outline.get(i) else {
                    continue;
                };
                let b = analytic::rasterize_layer(layer.points(), layer.verbs(), tx, ty, size_mul);
                if first {
                    acc = b;
                    first = false;
                } else {
                    acc = analytic::union_max(acc, b);
                }
            }
            // Opt-in CFF stem darkening (FreeType control points): unhinted
            // CFF outlines at small physical sizes wash out. Two-pass —
            // measure the median solid-ink run from the first-pass coverage,
            // then displace outline points outward by dw/2 along
            // orientation-aware vertex normals and re-rasterize. Gate:
            // caller opt-in AND layout size ≤ [`STEM_DARKENING_MAX_PX`] AND
            // the face carries a CFF table.
            if !acc.is_empty()
                && analytic::stem_darkening_enabled()
                && size <= STEM_DARKENING_MAX_PX
                && analytic::is_cff_outline(&font.data.bytes)
            {
                let w = analytic::median_ink_run(&acc);
                let dw = analytic::darken_delta(w);
                if dw > 0.0 {
                    acc = analytic::AnalyticBitmap::empty();
                    let mut first = true;
                    for i in 0..outline.len() {
                        let Some(layer) = outline.get(i) else {
                            continue;
                        };
                        let pts = analytic::offset_outward(layer.points(), layer.verbs(), dw * 0.5);
                        let b = analytic::rasterize_layer(&pts, layer.verbs(), tx, ty, size_mul);
                        if first {
                            acc = b;
                            first = false;
                        } else {
                            acc = analytic::union_max(acc, b);
                        }
                    }
                }
            }
        }
        if acc.is_empty() {
            // Empty coverage (e.g. space): cache the empty entry so the hot
            // path never pays for a repeated outline walk.
            self.bitmaps
                .store(cache_key, 0, CachedBitmap::new(0, 0, 0, 0, Vec::new()));
            return match self.bitmaps.get(&cache_key, 0) {
                Some(cached) => f(Some(GlyphBitmap {
                    left: cached.left,
                    top: cached.top,
                    width: cached.width,
                    height: cached.height,
                    data: &cached.data,
                })),
                None => {
                    self.bitmaps.note_miss();
                    f(None)
                }
            };
        }
        // Grid space is y-down with `top` = floor(min-y) (usually
        // negative); placement convention stores `-top` so backends keep
        // their `dev_y - top` formulas unchanged.
        self.bitmaps.store(
            cache_key,
            0,
            CachedBitmap::new(acc.left, -acc.top, acc.width, acc.height, acc.data),
        );
        match self.bitmaps.get(&cache_key, 0) {
            Some(cached) => f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            })),
            None => {
                self.bitmaps.note_miss();
                f(None)
            }
        }
    }

    /// Shared swash render at a subpixel phase (`px*0.25`, `py/{GLYPH_QUANTA_Y}`).
    #[allow(clippy::too_many_arguments)]
    fn render_swash(
        &self,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        _size_bits: u32,
        px: u8,
        py: u8,
        sources: &[Source],
    ) -> Option<swash::scale::image::Image> {
        let mut scaler = self.scaler.lock().unwrap();
        let sfont = swash::FontRef::from_index(&font.data.bytes, font.data.index as usize)?;
        let mut context = scaler
            .builder(sfont)
            .size(size)
            .hint(size <= SMALL_TEXT_HINT_CUTOFF_PX)
            .normalized_coords(font.coords.iter().copied())
            .build();
        let mut render = Render::new(sources);
        render.format(swash::zeno::Format::Alpha);
        // Rasterize at the requested subpixel phase: the caller places the
        // bitmap at `floor(pen) + phase/quanta` per axis, so the integer
        // blit composes exactly with no coverage redistribution.
        render.offset(swash::zeno::Vector::new(
            px as f32 * 0.25,
            py as f32 / GLYPH_QUANTA_Y as f32,
        ));
        render.render(&mut context, glyph_id as u16)
    }

    /// Normalizes caller quanta: X always lands on quarters; Y bins
    /// collapse to 0 while the baseline snap is armed (the 4x1 policy —
    /// see [`BASELINE_SNAP_Y`]) and hold `GLYPH_QUANTA_Y` bins otherwise.
    /// Locking the Y quantum here means glyphs allocate only the 4 X
    /// phases — 4 atlas slots instead of 16 — under the default policy.
    fn normalize_quanta(qx: u8, qy: u8) -> (u8, u8) {
        (qx & 3, qy & (GLYPH_QUANTA_Y - 1))
    }

    /// Base discriminator: font identity + glyph + size quantum + coords.
    pub(crate) fn base_key(font: &FontRef, glyph_id: u32, size_bits: u32) -> u64 {
        let mut h = FxHasher::default();
        (Arc::as_ptr(&font.data.bytes) as usize).hash(&mut h);
        font.data.index.hash(&mut h);
        glyph_id.hash(&mut h);
        size_bits.hash(&mut h);
        font.coords.as_ref().hash(&mut h);
        h.finish()
    }

    /// Cache key for exact-coverage slots: (base, analytic tag, qx, qy[, scale]).
    fn exact_cache_key(base: u64, qx: u8, qy: u8, scale: Option<f32>) -> GlyphKey {
        let (qx, qy) = (qx & 3, qy & (GLYPH_QUANTA_Y - 1));
        let mut h = FxHasher::default();
        base.hash(&mut h);
        ANALYTIC_TAG.hash(&mut h);
        qx.hash(&mut h);
        qy.hash(&mut h);
        if let Some(s) = scale {
            ((s * 16.0).round() as u16).hash(&mut h);
        }
        GlyphKey(h.finish())
    }
}

impl Default for GlyphRasterizer {
    fn default() -> Self {
        Self::new()
    }
}

/// Backend-agnostic glyph cache key (opaque). Derived by the rasterizer from
/// run data; engines treat it as opaque slot identity.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphKey(pub u64);

impl GlyphKey {
    pub(crate) fn new(v: u64) -> Self {
        Self(v)
    }
}
