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
use std::sync::Arc;

use parking_lot::Mutex;
use rustc_hash::FxHasher;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};

use riode_core::scene::glyph::{FontData, FontRef};

pub(crate) use riode_core::scene::snap::{quantize_y, GLYPH_QUANTA_Y};

use super::analytic;
use super::imports::*;
use super::glyph_cache::{CachedBitmap, GlyphBitmapCache, GlyphCacheBudget};
use super::Ink;
use super::GlyphStats;

/// Rasterized pixel buffer and metrics for an individual glyph.
pub(crate) struct GlyphBitmap<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
    /// Coverage or a colour picture, which is what decides whether a page can hold it.
    pub ink: Ink,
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

type Outline = swash::scale::outline::Outline;

fn integrate_outline(
    outline: &Outline,
    font: &FontRef,
    tx: f32,
    ty: f32,
    size_mul: f32,
) -> analytic::AnalyticBitmap {
    let mut acc = analytic::AnalyticBitmap::empty();
    let mut first = true;
    // `Marker::GlyphRaster` is pixel production, not the per-glyph entry: a cache hit costs no
    // raster, and the caller's emit closure is a different cost with its own pass. Bracketing the
    // entry here measured both and could not tell them apart (see `docs/glyph-baseline.md`).
    let _probe = riode_core::runtime::semantic_probe(riode_core::runtime::Marker::GlyphRaster);
    {
        let _span = tracing::info_span!(
            "Raster::GlyphIntegrate",
            layers = outline.len(),
            qx = tx,
            qy = ty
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
        if !acc.is_empty()
            && analytic::stem_darkening_enabled()
            && size_mul <= STEM_DARKENING_MAX_PX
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
    acc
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

    /// The bitmap half of a frame's glyph counts, taken straight from the cache.
    ///
    /// Raster *time* is not here: `Marker::GlyphRaster` brackets the two functions that produce
    /// pixels (`integrate_outline`, `render_swash`) for the semantic sample, so a second clock would
    /// be a second answer (`riode_core::runtime::MarkerSamples::duration_ns`).
    pub(crate) fn stats(&self) -> GlyphStats {
        let (bitmap_hits, bitmap_misses, bitmap_entries, bitmap_bytes, bitmap_evictions) =
            self.bitmaps.stats();
        GlyphStats {
            bitmap_hits,
            bitmap_misses,
            bitmap_entries: bitmap_entries as u64,
            bitmap_bytes: bitmap_bytes as u64,
            bitmap_evictions,
            colour_glyphs: self.bitmaps.colour_glyphs(),
            ..GlyphStats::default()
        }
    }

    /// Keeps `font`'s backing bytes alive for the lifetime of this rasterizer,
    /// so pointer-based cache keys can never be reused by another font.
    fn retain_font(&self, font: &FontRef) {
        self.retain_fonts(std::slice::from_ref(font));
    }

    /// Keeps every face a run references alive, under one lock.
    ///
    /// Both keys the glyph stack derives bake the allocation identity of the font's bytes, and the
    /// atlas outlives the run that filled it: a glyph served straight from a resident slot never
    /// reaches the rasterizer, so the emit path retains the whole run's faces up front rather than
    /// depending on a rasterization happening to have retained them.
    pub(crate) fn retain_fonts(&self, fonts: &[FontRef]) {
        let mut retained = self.retained_fonts.lock();
        for font in fonts {
            let bytes = Arc::as_ptr(&font.data.bytes) as usize;
            if !retained
                .iter()
                .any(|held| Arc::as_ptr(&held.bytes) as usize == bytes)
            {
                retained.push(Arc::clone(&font.data));
            }
        }
    }

    /// Empties the CPU bitmap cache, keeping the atlas — the state a probe needs to ask whether a
    /// resident glyph is drawn without the bitmap it was rasterized from.
    #[cfg(test)]
    pub(crate) fn clear_bitmap_cache(&self) {
        self.bitmaps.clear();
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
            texel::q16(size_mul).hash(&mut h);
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
            return f(Some(Self::bitmap_of(&cached)));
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

        // Grayscale coverage reaches the coverage page; a colour payload is kept whole and marked as
        // what it is, because the residency step — not this one — is what knows whether a page can
        // hold it. Subpixel masks and empty glyphs are still cached as an empty entry, so the hot
        // space key never pays for a repeated failed render.
        //
        // A colour payload is not an empty glyph and is counted apart: it is a *missing
        // representation* (Phase 4), and on screen the two are indistinguishable — a blank where a
        // glyph should be. The count is what says whether the missing path is theoretical or is
        // painting blanks in an app today.
        let bitmap = match &image {
            img if img.content == swash::scale::image::Content::Mask => CachedBitmap::new(
                img.placement.left,
                img.placement.top,
                img.placement.width,
                img.placement.height,
                img.data.clone(),
            ),
            img if img.content == swash::scale::image::Content::Color => {
                self.bitmaps.note_colour_glyph();
                CachedBitmap::colour(
                    img.placement.left,
                    img.placement.top,
                    img.placement.width,
                    img.placement.height,
                    img.data.clone(),
                )
            }
            _ => CachedBitmap::new(0, 0, 0, 0, Vec::new()),
        };
        // A bitmap the cap cannot hold comes back here: it is still this glyph's coverage, so it is
        // drawn from directly instead of being re-read out of a cache that refused it (T06).
        match self.bitmaps.store(cache_key, phase, bitmap) {
            Some(oversized) => f(Some(Self::bitmap_of(&oversized))),
            None => match self.bitmaps.get(&cache_key, phase) {
                Some(cached) => f(Some(Self::bitmap_of(&cached))),
                None => {
                    self.bitmaps.note_miss();
                    f(None)
                }
            },
        }
    }

    fn extract_outline(
        &self,
        font: &FontRef,
        glyph_id: u32,
        size: f32,
        size_mul: f32,
    ) -> Option<Outline> {
        let _span = tracing::info_span!("Raster::GlyphOutline", size = size * size_mul).entered();
        let mut scaler = self.scaler.lock();
        let Some(sfont) = swash::FontRef::from_index(&font.data.bytes, font.data.index as usize)
        else {
            drop(scaler);
            self.bitmaps.note_miss();
            return None;
        };
        let mut context = scaler
            .builder(sfont)
            .size(size * size_mul)
            .hint(size * size_mul <= SMALL_TEXT_HINT_CUTOFF_PX)
            .normalized_coords(font.coords.iter().copied())
            .build();
        let outline = if context.has_outlines() {
            context.scale_outline(u16::try_from(glyph_id).unwrap_or(u16::MAX))
        } else {
            None
        };
        drop(scaler);
        outline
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
            return f(Some(Self::bitmap_of(&cached)));
        }
        // Exact-phase fallback for non-analytic glyphs: the legacy phase
        // packs X quarters (low 2 bits) and Y bins above them, so the
        // asymmetric quanta map exactly with no coarsening.
        let fallback_phase = (qx & 3) | ((qy & (GLYPH_QUANTA_Y - 1)) << 2);

        let outline = self.extract_outline(font, glyph_id, size, size_mul);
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
        let acc = integrate_outline(&outline, font, tx, ty, size_mul);
        if acc.is_empty() {
            // Empty coverage (e.g. space): cache the empty entry so the hot
            // path never pays for a repeated outline walk.
            self.bitmaps
                .store(cache_key, 0, CachedBitmap::new(0, 0, 0, 0, Vec::new()));
            return match self.bitmaps.get(&cache_key, 0) {
                Some(cached) => f(Some(Self::bitmap_of(&cached))),
                None => {
                    self.bitmaps.note_miss();
                    f(None)
                }
            };
        }
        // Grid space is y-down with `top` = floor(min-y) (usually
        // negative); placement convention stores `-top` so backends keep
        // their `dev_y - top` formulas unchanged.
        let bitmap = CachedBitmap::new(acc.left, -acc.top, acc.width, acc.height, acc.data);
        match self.bitmaps.store(cache_key, 0, bitmap) {
            Some(oversized) => f(Some(Self::bitmap_of(&oversized))),
            None => match self.bitmaps.get(&cache_key, 0) {
                Some(cached) => f(Some(Self::bitmap_of(&cached))),
                None => {
                    self.bitmaps.note_miss();
                    f(None)
                }
            },
        }
    }

    /// A cached entry as the borrow the caller's closure reads.
    fn bitmap_of(cached: &CachedBitmap) -> GlyphBitmap<'_> {
        GlyphBitmap {
            left: cached.left,
            top: cached.top,
            width: cached.width,
            height: cached.height,
            data: &cached.data,
            ink: cached.ink,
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
        let _probe = riode_core::runtime::semantic_probe(riode_core::runtime::Marker::GlyphRaster);
        let mut scaler = self.scaler.lock();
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
        render.render(&mut context, u16::try_from(glyph_id).unwrap_or(u16::MAX))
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
            texel::q16(s).hash(&mut h);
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
