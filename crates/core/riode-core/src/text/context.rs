// Single responsibility: Font database storage, lifetime management, and shaping dispatcher.

use crate::foundation::Constraints;
use crate::scene::snap::GLYPH_QUANTA_Y;
#[cfg(feature = "text-runtime")]
use crate::text::analytic;
use crate::text::cache::ShapedTextCache;
use crate::text::config::TextConfig;
use crate::text::engine::ParleyEngine;
use crate::text::glyph::GlyphKey;
use crate::text::glyph_cache::{CachedBitmap, GlyphBitmapCache, GlyphCacheBudget, GlyphCacheStats};
use crate::text::layout::TextLayout;
use crate::text::min_content;
use crate::text::config::TextShapeParams;
use crate::text::shaper::{TextRuntime, TextShaper};
#[cfg(feature = "text-runtime")]
use rustc_hash::FxHasher;
#[cfg(feature = "text-runtime")]
use std::hash::{Hash, Hasher};
#[cfg(feature = "text-runtime")]
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use std::sync::{Arc, Mutex};

impl TextRuntime for TextContext {
    fn shape_config(&self, config: &TextConfig, constraints: Constraints) -> Arc<TextLayout> {
        TextContext::shape_config(self, config, constraints)
    }

    fn load_font(&self, bytes: &[u8]) {
        TextContext::load_font(self, bytes)
    }

    fn raster_glyph_exact(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        f: &mut dyn FnMut(Option<GlyphBitmap<'_>>),
    ) {
        TextContext::raster_glyph_exact(self, key, qx, qy, |bmp| f(bmp));
    }

    fn raster_glyph_exact_scaled(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        scale: f32,
        f: &mut dyn FnMut(Option<GlyphBitmap<'_>>),
    ) {
        TextContext::raster_glyph_exact_scaled(self, key, qx, qy, scale, |bmp| f(bmp));
    }
}

/// Size at or below which outlines rasterize hinted: grid-fit stems carry
/// small UI text, while display type above it stays linear and smooth.
pub const SMALL_TEXT_HINT_CUTOFF_PX: f32 = 16.0;

/// Layout-size ceiling for opt-in CFF stem darkening: darkening calibrates
/// small physical text only; at or above this size stems are wide enough
/// that FreeType's curve returns Δw = 0 anyway.
pub const STEM_DARKENING_MAX_PX: f32 = 14.0;

/// Baseline snap for text Y placement (GPUI's 4x1 policy, default ON; the
/// `B` debug key A/Bs against the legacy 4x4 mode): glyph pens snap Y to
/// whole device pixels (X keeps quarter quanta) instead of quantizing both
/// axes to quarters. Rasterization follows: with the snap armed, the exact
/// and hinted raster entry points lock `qy = 0`, so every glyph occupies
/// only the 4 X phases — a 75% cut in atlas slots and bitmap-cache churn
/// with no perceptible quality loss on horizontal text. Read by the bitmap
/// engines on every emit; cache keys on both sides include the flag, so
/// toggling never replays stale verts. Vello engines ignore it (exact
/// positions are their reference behavior).
pub static BASELINE_SNAP_Y: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether baseline Y-snap is currently armed (see [`BASELINE_SNAP_Y`]).
pub fn baseline_snap_y() -> bool {
    BASELINE_SNAP_Y.load(std::sync::atomic::Ordering::Relaxed)
}

/// Flips baseline Y-snap, returning the new state. Called by the `B`
/// debug key (now A/Bs against the default 4x1 policy); logs so the
/// terminal shows which mode rendered.
pub fn toggle_baseline_snap_y() -> bool {
    let next = !baseline_snap_y();
    BASELINE_SNAP_Y.store(next, std::sync::atomic::Ordering::Relaxed);
    tracing::info!(snap = next, "baseline Y-snap {}", if next { "ON" } else { "OFF" });
    next
}

/// Quantizes a device scale factor for raster identity: 1/16 steps over
/// [0.5, 4.0], with near-unity scales snapping to exactly 1.0 so the
/// scale-aware path shares cache slots with the unscaled path.
pub fn quantize_raster_scale(scale: f32) -> f32 {
    if !scale.is_finite() || (scale - 1.0).abs() < 1e-4 {
        return 1.0;
    }
    ((scale * 16.0).round() / 16.0).clamp(0.5, 4.0)
}

/// Rasterized pixel buffer and metrics for an individual glyph.
pub struct GlyphBitmap<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

/// Retained typography context providing font loading, layout shaping, and glyph rasterization.
#[derive(Clone)]
pub struct TextContext {
    pub(crate) engine: ParleyEngine,
    #[cfg(feature = "text-runtime")]
    scaler: Arc<Mutex<ScaleContext>>,
    cache: ShapedTextCache,
    bitmaps: GlyphBitmapCache,
    pub(crate) font_blobs: Arc<Mutex<Vec<Arc<Vec<u8>>>>>,
    /// Live-resize hint: frames remaining in the "resizing" window, set by
    /// `Engine::resize`, ticked once per frame. While active, shaping misses
    /// reuse nearby widths instead of cold-shaping every 1/16px bucket.
    resize_hint: Arc<std::sync::atomic::AtomicU8>,
}

/// Frames a resize keeps nearby-width reuse alive. Covers drag bursts
/// (resize() refreshes on every tick); expiry returns to exact shaping.
const RESIZE_HINT_FRAMES: u8 = 6;

/// Width tolerance for nearby reuse, in 1/16px quanta (±0.5px).
const NEARBY_TOLERANCE_QUANTA: u32 = 8;

/// Tag mixed into analytic cache keys so exact-coverage slots can never
/// collide with phase-bitmap or scaled-bitmap slots sharing the cache.
const ANALYTIC_TAG: u64 = 0x616E616C79746963;

/// Tag mixed into hinted-variant cache keys so per-quantum swash bitmaps
/// can never collide with analytic, phase-bitmap, or scaled-bitmap slots.
const HINTED_TAG: u64 = 0x68696E7465640001;

/// Miss threshold for parallel batch shaping: below this, thread
/// spawn/sync costs exceed the shaping work itself.
pub const PARALLEL_SHAPE_THRESHOLD: usize = 8;

impl TextContext {
    /// Constructs a clean text context with an empty font database.
    pub fn new() -> Self {
        Self::with_glyph_budget(GlyphCacheBudget::default())
    }

    /// Constructs a text context under an explicit glyph bitmap budget.
    ///
    /// A `min == max` budget pins the cap (deterministic/embedded targets).
    pub fn with_glyph_budget(budget: GlyphCacheBudget) -> Self {
        let engine = ParleyEngine::new();
        let font_blobs = Arc::clone(&engine.font_blobs);
        let ctx = Self {
            engine,
            #[cfg(feature = "text-runtime")]
            scaler: Arc::new(Mutex::new(ScaleContext::new())),
            cache: ShapedTextCache::new(),
            bitmaps: GlyphBitmapCache::with_budget(budget),
            font_blobs,
            resize_hint: Arc::new(std::sync::atomic::AtomicU8::new(0)),
        };
        // Self-install as the process-wide runtime on first construction: every
        // later clone shares the same Arc'd interior (caches, font db), so the
        // engine's instance and the text service are one. First one wins.
        crate::text::set_shared_text(Arc::new(ctx.clone()));
        ctx
    }

    /// Marks a live resize in progress (called by `Engine::resize` when the
    /// size actually changes). Refreshes on every tick of a drag.
    pub(crate) fn set_resize_hint(&self) {
        self.resize_hint
            .store(RESIZE_HINT_FRAMES, std::sync::atomic::Ordering::Relaxed);
    }

    /// Ages the resize hint by one frame (called once per frame). Also
    /// advances the `key_map` epoch clock: the per-frame tick is the single
    /// monotonic frame boundary the generational sweep ages against.
    pub(crate) fn tick_resize_hint(&self) {
        crate::text::engine::tick_key_epoch();
        let _ = self.resize_hint.try_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |v| v.checked_sub(1),
        );
    }

    /// Whether a resize drag is considered in flight.
    pub(crate) fn resizing(&self) -> bool {
        self.resize_hint.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    /// Overrides the glyph bitmap budget on an existing context.
    pub fn set_glyph_budget(&mut self, budget: GlyphCacheBudget) {
        self.bitmaps = GlyphBitmapCache::with_budget(budget);
    }

    /// Returns a telemetry snapshot of the glyph bitmap cache.
    pub fn glyph_cache_stats(&self) -> GlyphCacheStats {
        self.bitmaps.stats()
    }

    /// Loads TrueType/OpenType font bytes into context and retains binary handle for GPU engines.
    pub fn load_font(&self, bytes: &[u8]) {
        let blob = Arc::new(bytes.to_vec());
        let index = {
            let mut blobs = self.font_blobs.lock().unwrap();
            let index = blobs.len();
            blobs.push(Arc::clone(&blob));
            index
        };
        self.engine.load_font_blob(blob, index);
    }

    /// Loads a font file from disk into the database for lazy system registration.
    pub fn load_font_file(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        let bytes = std::fs::read(path)?;
        self.load_font(&bytes);
        Ok(())
    }

    /// Accesses retained raw font binary data by registration index.
    pub fn font_data(&self, index: usize) -> Option<Arc<Vec<u8>>> {
        self.font_blobs.lock().unwrap().get(index).cloned()
    }

    /// Resolved variable-font instance behind an opaque glyph key, as raw
    /// normalized coordinates (F2Dot14 bits, one per axis).
    ///
    /// GPU vector paths (Vello `draw_glyphs`) need this per run: the blob
    /// alone always resolves to the default instance, so weight/width
    /// variations would silently render as Regular without it.
    pub fn glyph_coords(&self, key: GlyphKey) -> Option<Vec<i16>> {
        let mut map = self.engine.key_map.lock().unwrap();
        // Tripwire: unbounded identity generation (e.g. per-frame variation
        // coordinates) would grow the map without bound — the sweep in
        // `runs.rs` bounds legitimate growth; this warns about pathological
        // input once past 64k distinct glyphs.
        if map.len() > 65536 {
            static WARNED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                tracing::warn!(
                    glyph_keys = map.len(),
                    "key_map past 64k entries: unbounded growth, audit shaping inputs (further warnings silent)"
                );
            }
        }
        map.get_mut(&key).map(|rk| {
            rk.last_used = crate::text::engine::key_epoch();
            rk.coords.clone()
        })
    }

    /// Shapes a text string into multi-line glyph runs under given constraints.
    pub fn shape(&self, params: TextShapeParams) -> Arc<TextLayout> {
        if let Some(cached) = self.cache.get(&params) {
            return cached;
        }
        // Live resize: reuse a nearby width instead of cold-shaping every
        // 1/16px bucket the drag crosses. Not stored (cache stays exact);
        // on release the hint expires and misses shape precisely.
        if self.resizing() {
            if let Some(near) = self.cache.get_nearby(&params, NEARBY_TOLERANCE_QUANTA) {
                return near;
            }
        }
        let layout = Arc::new(self.engine.shape(params));
        self.cache.store(&params, Arc::clone(&layout));
        layout
    }

    /// Shapes a batch of strings, parallelizing cache misses across threads.
    ///
    /// Cache hits resolve inline in order; misses below
    /// [`PARALLEL_SHAPE_THRESHOLD`] shape inline, larger bursts split across
    /// scoped workers. Each worker owns a cloned font collection plus its own
    /// thread-local layout scratch (see `shape.rs`), so only short cache/lock
    /// operations are shared — no global build mutex convoys.
    pub fn shape_many(&self, params: &[TextShapeParams<'_>]) -> Vec<Arc<TextLayout>> {
        let mut out: Vec<Option<Arc<TextLayout>>> = params.iter().map(|_| None).collect();
        let mut misses = Vec::new();
        for (i, p) in params.iter().enumerate() {
            match self.cache.get(p) {
                Some(hit) => out[i] = Some(hit),
                None => misses.push(i),
            }
        }
        if misses.is_empty() {
            return out
                .into_iter()
                .map(|o| o.expect("hits fill every slot"))
                .collect();
        }
        // Live resize: drain misses through nearby-width reuse first (same
        // contract as `shape`: not stored, settles exact on release).
        if self.resizing() {
            misses.retain(|&i| match self.cache.get_nearby(&params[i], NEARBY_TOLERANCE_QUANTA) {
                Some(near) => {
                    out[i] = Some(near);
                    false
                }
                None => true,
            });
            if misses.is_empty() {
                return out
                    .into_iter()
                    .map(|o| o.expect("nearby fills every slot"))
                    .collect();
            }
        }
        if misses.len() < PARALLEL_SHAPE_THRESHOLD {
            for i in misses {
                let layout = Arc::new(self.engine.shape(params[i]));
                self.cache.store(&params[i], Arc::clone(&layout));
                out[i] = Some(layout);
            }
        } else {
            // Snapshot the shared collection once; workers clone per thread so
            // late registrations (after this call) are consistently excluded.
            let base = self.engine.font_ctx.lock().unwrap().clone();
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(misses.len())
                .max(1);
            let chunk = misses.len().div_ceil(workers);
            let mut results = Vec::with_capacity(misses.len());
            std::thread::scope(|s| {
                let mut handles = Vec::new();
                for ids in misses.chunks(chunk) {
                    // Cloned per worker up front: `move` then carries the chunk
                    // reference (into `misses`, outlives the scope) plus this
                    // owned context, without dragging `base` along.
                    let worker_fcx = base.clone();
                    handles.push(s.spawn(move || {
                        let mut fcx = worker_fcx;
                        let mut done = Vec::with_capacity(ids.len());
                        for &i in ids {
                            let layout = Arc::new(self.engine.shape_with(&mut fcx, params[i]));
                            self.cache.store(&params[i], Arc::clone(&layout));
                            done.push((i, layout));
                        }
                        done
                    }));
                }
                for h in handles {
                    results.extend(h.join().expect("shaping worker panicked"));
                }
            });
            for (i, layout) in results {
                out[i] = Some(layout);
            }
        }
        out.into_iter()
            .map(|o| o.expect("every slot is filled"))
            .collect()
    }

    /// Shapes text directly from configuration specification under layout constraints.
    pub fn shape_config(&self, config: &TextConfig, constraints: Constraints) -> Arc<TextLayout> {
        self.shape(TextShapeParams {
            text: &config.content,
            font: config.font_id,
            family: config.family.as_deref(),
            style: config.style,
            size: config.size,
            line_height: config.line_height.resolve(config.size),
            letter_spacing: config.letter_spacing,
            align: config.align,
            wrap: config.wrap,
            overflow: config.overflow,
            max_lines: config.max_lines,
            weight: config.weight,
            variations: &config.variations,
            constraints,
        })
    }

    /// Shapes pre-shaped build-time text into a layout, seeding the glyph
    /// bitmap cache from the embedded bitmaps.
    ///
    /// No parley shaping, no swash rasterization, no font lookup: the blob
    /// carries exact advances and integer-snapped coverage. Bitmaps seed
    /// the cache on first use (check-then-store); later frames hit the same
    /// blit path as runtime-shaped glyphs.
    pub fn shape_pre_shaped(&self, pre: &crate::text::preshaped::PreShapedText) -> Arc<TextLayout> {
        for (key, left, top, w, h, data) in pre.bitmaps() {
            if self.bitmaps.get(&key, 0).is_none() {
                self.bitmaps.store(
                    key,
                    0,
                    CachedBitmap::new(left, top, w, h, data.to_vec()),
                );
            }
        }
        Arc::new(pre.to_layout())
    }

    /// Widest unbreakable segment of a run: its min-content inline size, i.e. CSS `min-width: auto`.
    ///
    /// Computed from the unbounded layout, which `Size::Fit` text already shapes and caches, so
    /// measuring the floor costs no extra shaping pass. A `NoWrap` run cannot break at all,
    /// so its floor is its full (max-content) width.
    pub fn min_inline_width(&self, config: &TextConfig) -> f32 {
        let layout = self.shape_config(config, Constraints::UNCONSTRAINED);
        if config.wrap.is_nowrap() {
            return layout.total_size.width;
        }
        min_content::min_inline_width(&config.content, &layout.lines)
    }

    /// Full single-line width of a run: its max-content inline size.
    ///
    /// Same unbounded cached layout as [`Self::min_inline_width`]; no extra shaping.
    pub fn max_inline_width(&self, config: &TextConfig) -> f32 {
        let layout = self.shape_config(config, Constraints::UNCONSTRAINED);
        min_content::max_inline_width(&layout.lines)
    }

    /// Rasterizes a glyph by opaque key and subpixel phase, invoking the
    /// consumer closure with bitmap data.
    ///
    /// The key encodes (font, glyph id, size, variation instance); `phase`
    /// packs X quarter-pixel bins in the low 2 bits and Y bins (see
    /// `GLYPH_QUANTA_Y`) above them (values wrap per axis). Bitmaps are memoized per
    /// (key, phase) in a bounded adaptive cache, so repeated requests cost
    /// one hash lookup instead of a full swash re-render.
    ///
    /// Outlines rasterize hinted at or below [`SMALL_TEXT_HINT_CUTOFF_PX`]
    /// (grid-fit stems carry small UI text) and linear above it (display
    /// type stays smooth; swash's hinter preserves linear metrics anyway,
    /// so hinting never snaps advances).
    #[cfg(feature = "text-runtime")]
    pub fn raster_glyph<R>(
        &self,
        key: GlyphKey,
        phase: u8,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        self.raster_inner(key, key, phase, 1.0, f)
    }

    /// Rasterizes a glyph at `size * quantize_raster_scale(scale)`, for
    /// device-pixel coverage on HiDPI displays.
    ///
    /// Bitmaps land in distinct cache slots derived from the scale, so the
    /// unscaled path (and every existing caller, e.g. tiny-skia) is
    /// untouched. Returned metrics are in *scaled* pixels: divide bearings
    /// and dimensions by [`quantize_raster_scale(scale)`] to recover layout
    /// units. Near-unity scales delegate to [`Self::raster_glyph`] exactly
    /// (shared slot, shared bitmap).
    #[cfg(feature = "text-runtime")]
    pub fn raster_glyph_scaled<R>(
        &self,
        key: GlyphKey,
        phase: u8,
        scale: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        let sq = quantize_raster_scale(scale);
        if sq == 1.0 {
            return self.raster_glyph(key, phase, f);
        }
        let mut h = FxHasher::default();
        key.0.hash(&mut h);
        ((sq * 16.0).round() as u16).hash(&mut h);
        self.raster_inner(GlyphKey(h.finish()), key, phase, sq, f)
    }

    /// Rasterizes a glyph with exact analytic coverage at a subpixel
    /// position, invoking the consumer closure with bitmap data.
    ///
    /// Unlike [`Self::raster_glyph`] (which rasterizes swash bitmaps at phase
    /// bins and leaves the caller to interpolate the remainder), this path
    /// flattens the glyph outline and integrates exact pixel coverage at
    /// `(qx/4, qy/GLYPH_QUANTA_Y)` via [`analytic`](crate::text::analytic):
    /// X quarters, Y `GLYPH_QUANTA_Y` bins (see
    /// [`GLYPH_QUANTA_Y`](crate::scene::snap::GLYPH_QUANTA_Y)).
    /// The caller integer-places the result: residual placement error is at
    /// most 1/8px on X and half a Y bin with no coverage smoothing, so
    /// subpixel text stays as sharp as pixel-aligned text. Bitmaps are
    /// memoized per (key, qx, qy) in distinct cache slots that cannot
    /// collide with phase or scaled slots.
    ///
    /// Glyphs with no scalable outline (bitmap-emoji strikes), color
    /// outlines, or outlines larger than the analytic cap fall back to
    /// [`Self::raster_glyph`] at the matching phase, so behavior is total.
    #[cfg(feature = "text-runtime")]
    pub fn raster_glyph_exact<R>(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        let (qx, qy) = Self::normalize_quanta(qx, qy);
        let cache_key = Self::exact_cache_key(key, qx, qy, None);
        self.raster_exact_inner(cache_key, key, qx, qy, 1.0, f)
    }

    /// Scaled sibling of [`Self::raster_glyph_exact`] for device-pixel
    /// engines (wgpu): the outline rasterizes at
    /// `size * quantize_raster_scale(scale)` and metrics arrive in scaled
    /// px (divide by q to recover layout units). Near-unity scales
    /// delegate to [`Self::raster_glyph_exact`] exactly (shared slot,
    /// shared bitmap). Slots hash an extra scale term, so they never
    /// collide with unscaled exact slots or any phase slot.
    #[cfg(feature = "text-runtime")]
    pub fn raster_glyph_exact_scaled<R>(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        scale: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        let sq = quantize_raster_scale(scale);
        if sq == 1.0 {
            return self.raster_glyph_exact(key, qx, qy, f);
        }
        let (qx, qy) = Self::normalize_quanta(qx, qy);
        let cache_key = Self::exact_cache_key(key, qx, qy, Some(sq));
        self.raster_exact_inner(cache_key, key, qx, qy, sq, f)
    }

    /// Rasterizes a glyph with the hinter engaged at a quarter-pixel
    /// subpixel position, invoking the consumer closure with bitmap data.
    ///
    /// This is the GPUI/dwrite-shaped small-text path: unlike
    /// [`Self::raster_glyph_exact`] (one hinted outline translated per
    /// quantum), each variant re-renders through swash with a fractional
    /// offset, so the hinter grid-fits stems at the true raster position —
    /// the mechanism that keeps small web text legible. Sources prefer an
    /// embedded strike at the exact size, then the hinted outline
    /// (`[Bitmap(ExactSize), Outline]`). X carries quarters, Y carries
    /// `GLYPH_QUANTA_Y` bins (matching the analytic policy — currently no
    /// callers, kept coherent as the A/B spare).
    ///
    /// Bitmaps are memoized per (key, qx, qy[, scale]) in tagged slots that
    /// cannot collide with any other slot family. Non-grayscale results
    /// (color outlines, bitmap-emoji strikes, empty/missing glyphs) fall
    /// through to [`Self::raster_glyph_exact`] at the same quantum, which
    /// itself falls back to the swash phase path — so behavior is total
    /// and the caller needs no second call site.
    ///
    /// Callers must only use this for hinted sizes (at or below
    /// [`SMALL_TEXT_HINT_CUTOFF_PX` in layout px) and translation-only
    /// placement: hinting is meaningless under rotation/scale, where the
    /// analytic path stays correct.
    #[cfg(feature = "text-runtime")]
    pub fn raster_glyph_hinted_scaled<R>(
        &self,
        key: GlyphKey,
        qx: u8,
        qy: u8,
        scale: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        let (qx, qy) = Self::normalize_quanta(qx, qy);
        let sq = quantize_raster_scale(scale);
        let sq_opt = (sq != 1.0).then_some(sq);
        let cache_key = Self::hinted_cache_key(key, qx, qy, sq_opt);
        if let Some(cached) = self.bitmaps.get(&cache_key, 0) {
            return f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            }));
        }
        let rk = self.engine.key_map.lock().unwrap().get_mut(&key).map(|rk| {
            rk.last_used = crate::text::engine::key_epoch();
            rk.clone()
        });
        let Some(rk) = rk else {
            self.bitmaps.note_miss();
            return f(None);
        };
        let size = f32::from_bits(rk.size_bits) * sq;
        let mut scaler = self.scaler.lock().unwrap();
        let Some(font) = swash::FontRef::from_index(rk.font.data.data(), rk.font.index as usize)
        else {
            drop(scaler);
            self.bitmaps.note_miss();
            return f(None);
        };
        let mut context = scaler
            .builder(font)
            .size(size)
            // Vello-mode: hinter off at all sizes. A once-fitted outline
            // translated per quantum lands its sharpened stems fractionally
            // off-grid (rough edges the boost then amplifies); linear
            // outlines translate exactly and stay smooth like vello's
            // unhinted coverage. (The legacy phase fallback below keeps
            // its own hint policy for color/oversized glyphs.)
            .hint(false)
            .normalized_coords(&rk.coords)
            .build();
        let mut render = Render::new(&[
            Source::Bitmap(StrikeWith::ExactSize),
            Source::Outline,
        ]);
        render.format(swash::zeno::Format::Alpha);
        // The outline is drawn at `size` (scaled px) and the offset lives
        // in the same space, so q/4 output px == q/4 device px on each
        // axis. (GPUI divides its variant offset by its scale factor and
        // pins Y to one variant; at scale 1 the X forms agree —
        // dimensionally this is the exact one for integer-anchor
        // placement; X stays quarters, Y follows `GLYPH_QUANTA_Y` per the shared policy.)
        render.offset(swash::zeno::Vector::new(
            qx as f32 * 0.25,
            qy as f32 / GLYPH_QUANTA_Y as f32,
        ));
        let image = render.render(&mut context, rk.glyph_id as u16);
        drop(scaler);
        match image {
            Some(ref img) if img.content == swash::scale::image::Content::Mask => {
                self.bitmaps.store(
                    cache_key,
                    0,
                    CachedBitmap::new(
                        img.placement.left,
                        img.placement.top,
                        img.placement.width,
                        img.placement.height,
                        img.data.clone(),
                    ),
                );
                match self.bitmaps.get(&cache_key, 0) {
                    Some(cached) => f(Some(GlyphBitmap {
                        left: cached.left,
                        top: cached.top,
                        width: cached.width,
                        height: cached.height,
                        data: &cached.data,
                    })),
                    None => f(Some(GlyphBitmap {
                        left: img.placement.left,
                        top: img.placement.top,
                        width: img.placement.width,
                        height: img.placement.height,
                        data: &img.data,
                    })),
                }
            }
            _ => self.raster_exact_inner(
                Self::exact_cache_key(key, qx, qy, sq_opt),
                key,
                qx,
                qy,
                sq,
                f,
            ),
        }
    }

    /// Normalizes caller quanta: X always lands on quarters; Y bins
    /// collapse to 0 while the baseline snap is armed (the 4x1 policy —
    /// see [`BASELINE_SNAP_Y`]) and hold `GLYPH_QUANTA_Y` bins otherwise.
    /// Locking the Y quantum here means glyphs allocate only the 4 X
    /// phases — 4 atlas slots instead of 16 — under the default policy.
    #[cfg(feature = "text-runtime")]
    fn normalize_quanta(qx: u8, qy: u8) -> (u8, u8) {
        (qx & 3, qy & (GLYPH_QUANTA_Y - 1))
    }

    /// Cache key for hinted-variant slots: (key, hinted tag, qx, qy[, scale]).
    #[cfg(feature = "text-runtime")]
    fn hinted_cache_key(key: GlyphKey, qx: u8, qy: u8, scale: Option<f32>) -> GlyphKey {
        let mut h = FxHasher::default();
        key.0.hash(&mut h);
        HINTED_TAG.hash(&mut h);
        (qx & 3).hash(&mut h);
        (qy & (GLYPH_QUANTA_Y - 1)).hash(&mut h);
        if let Some(s) = scale {
            ((s * 16.0).round() as u16).hash(&mut h);
        }
        GlyphKey(h.finish())
    }

    /// Cache key for exact-coverage slots: (key, analytic tag, qx, qy[,
    /// scale]), with X quarters and Y `GLYPH_QUANTA_Y` bins. Re-keyed when Y
    /// changed quantum counts (old slots simply miss once and repopulate —
    /// no migration, no collision by construction).
    #[cfg(feature = "text-runtime")]
    fn exact_cache_key(key: GlyphKey, qx: u8, qy: u8, scale: Option<f32>) -> GlyphKey {
        let (qx, qy) = (qx & 3, qy & (GLYPH_QUANTA_Y - 1));
        let mut h = FxHasher::default();
        key.0.hash(&mut h);
        ANALYTIC_TAG.hash(&mut h);
        qx.hash(&mut h);
        qy.hash(&mut h);
        if let Some(s) = scale {
            ((s * 16.0).round() as u16).hash(&mut h);
        }
        GlyphKey(h.finish())
    }

    /// Total fallback for non-analytic glyphs (bitmap-emoji strikes, color
    /// outlines, oversized outlines): the swash phase path at the matching
    /// phase, at the same raster scale as the caller.
    #[cfg(feature = "text-runtime")]
    fn raster_exact_fallback<R>(
        &self,
        key: GlyphKey,
        fallback_phase: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        if size_mul == 1.0 {
            self.raster_glyph(key, fallback_phase, f)
        } else {
            self.raster_glyph_scaled(key, fallback_phase, size_mul, f)
        }
    }

    #[cfg(feature = "text-runtime")]
    fn raster_exact_inner<R>(
        &self,
        cache_key: GlyphKey,
        map_key: GlyphKey,
        qx: u8,
        qy: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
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

        let rk = self.engine.key_map.lock().unwrap().get_mut(&map_key).map(|rk| {
            rk.last_used = crate::text::engine::key_epoch();
            rk.clone()
        });
        let Some(rk) = rk else {
            self.bitmaps.note_miss();
            return f(None);
        };
        let size = f32::from_bits(rk.size_bits) * size_mul;
        // Outline extraction holds the scaler lock; the (expensive)
        // coverage integration below runs lock-free on the owned outline.
        let outline = {
            let _span =
                tracing::info_span!("Raster::GlyphOutline", size = size).entered();
            let mut scaler = self.scaler.lock().unwrap();
            let Some(font) =
                swash::FontRef::from_index(rk.font.data.data(), rk.font.index as usize)
            else {
                drop(scaler);
                self.bitmaps.note_miss();
                return f(None);
            };
            let mut context = scaler
                .builder(font)
                .size(size)
                .hint(size <= SMALL_TEXT_HINT_CUTOFF_PX)
                .normalized_coords(&rk.coords)
                .build();
            let outline = if context.has_outlines() {
                context.scale_outline(rk.glyph_id as u16)
            } else {
                None
            };
            drop(scaler);
            outline
        };
        let Some(outline) = outline else {
            return self.raster_exact_fallback(map_key, fallback_phase, size_mul, f);
        };
        if outline.is_color() || outline.is_empty() {
            return self.raster_exact_fallback(map_key, fallback_phase, size_mul, f);
        }
        // Oversized outlines bypass the analytic path (bounded work per
        // miss): the swash bitmap path handles them, including its own
        // oversized-bypass convention.
        let bounds = outline.bounds();
        if bounds.width() > 512.0 || bounds.height() > 512.0 {
            return self.raster_exact_fallback(map_key, fallback_phase, size_mul, f);
        }
        // Translation lives in scaled-path units: X quarters, Y
        // `GLYPH_QUANTA_Y` bins (shared asymmetric-quanta policy — see
        // exact_cache_key).
        let (tx, ty) = (
            qx as f32 * 0.25,
            qy as f32 / GLYPH_QUANTA_Y as f32,
        );
        let mut acc = analytic::AnalyticBitmap::empty();
        let mut first = true;
        let layers = outline.len();
        {
            let _span = tracing::info_span!("Raster::GlyphIntegrate",
                layers = layers, qx = qx, qy = qy).entered();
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
            // then displace outline points outward by Δw/2 along
            // orientation-aware vertex normals and re-rasterize. Gate:
            // caller opt-in AND layout size ≤ [`STEM_DARKENING_MAX_PX`] AND
            // the face carries a CFF table (native TrueType bytecode hinting
            // is not detectable through swash, so TrueType faces are never
            // darkened — hinting already sharpens stems there).
            if !acc.is_empty()
                && analytic::stem_darkening_enabled()
                && f32::from_bits(rk.size_bits) <= STEM_DARKENING_MAX_PX
                && analytic::is_cff_outline(rk.font.data.data())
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
                        let pts =
                            analytic::offset_outward(layer.points(), layer.verbs(), dw * 0.5);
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

    #[cfg(feature = "text-runtime")]
    fn raster_inner<R>(
        &self,
        cache_key: GlyphKey,
        map_key: GlyphKey,
        phase: u8,
        size_mul: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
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

        let rk = self.engine.key_map.lock().unwrap().get_mut(&map_key).map(|rk| {
            rk.last_used = crate::text::engine::key_epoch();
            rk.clone()
        });
        let Some(rk) = rk else {
            self.bitmaps.note_miss();
            return f(None);
        };
        let size = f32::from_bits(rk.size_bits) * size_mul;
        let mut scaler = self.scaler.lock().unwrap();
        let Some(font) = swash::FontRef::from_index(rk.font.data.data(), rk.font.index as usize)
        else {
            drop(scaler);
            self.bitmaps.note_miss();
            return f(None);
        };
        let mut context = scaler
            .builder(font)
            .size(size)
            .hint(size <= SMALL_TEXT_HINT_CUTOFF_PX)
            .normalized_coords(&rk.coords)
            .build();
        // Rasterize at the requested subpixel phase: the caller places the
        // bitmap at `floor(pen) + phase/quanta` per axis, so the integer
        // blit composes exactly with no coverage redistribution.
        let mut render = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ]);
        render.offset(swash::zeno::Vector::new(
            px as f32 * 0.25,
            py as f32 / GLYPH_QUANTA_Y as f32,
        ));
        let image = render.render(&mut context, rk.glyph_id as u16);
        drop(scaler);

        // Grayscale coverage reaches the blit path; anything else (color
        // outlines/bitmaps carry RGBA payloads the compositor cannot consume,
        // empty glyphs carry no ink) is cached as an empty entry so the hot
        // space key never pays for a repeated failed render.
        let (bitmap, fallback) = match image {
            Some(ref img) if img.content == swash::scale::image::Content::Mask => (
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
        // back to the freshly rendered image itself (downsampled copy when SS).
        match self.bitmaps.get(&cache_key, phase) {
            Some(cached) => f(Some(GlyphBitmap {
                left: cached.left,
                top: cached.top,
                width: cached.width,
                height: cached.height,
                data: &cached.data,
            })),
            None if fallback => match image {
                Some(ref img) => f(Some(GlyphBitmap {
                    left: img.placement.left,
                    top: img.placement.top,
                    width: img.placement.width,
                    height: img.placement.height,
                    data: &img.data,
                })),
                None => {
                    self.bitmaps.note_miss();
                    f(None)
                }
            },
            None => {
                self.bitmaps.note_miss();
                f(None)
            }
        }
    }
}

impl Default for TextContext {
    fn default() -> Self {
        Self::new()
    }
}

// ── Stub rasterization when `text-runtime` is off: no glyphs rasterize. ──
#[cfg(not(feature = "text-runtime"))]
impl TextContext {
    pub fn raster_glyph<R>(
        &self,
        _key: GlyphKey,
        _phase: u8,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        self.bitmaps.note_miss();
        f(None)
    }

    pub fn raster_glyph_scaled<R>(
        &self,
        _key: GlyphKey,
        _phase: u8,
        _scale: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        self.bitmaps.note_miss();
        f(None)
    }

    pub fn raster_glyph_exact<R>(
        &self,
        _key: GlyphKey,
        _qx: u8,
        _qy: u8,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        self.bitmaps.note_miss();
        f(None)
    }

    pub fn raster_glyph_exact_scaled<R>(
        &self,
        _key: GlyphKey,
        _qx: u8,
        _qy: u8,
        _scale: f32,
        f: impl FnOnce(Option<GlyphBitmap>) -> R,
    ) -> R {
        self.bitmaps.note_miss();
        f(None)
    }
}
