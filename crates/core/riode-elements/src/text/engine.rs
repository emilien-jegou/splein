// Single responsibility: Parley shaper construction, font loading, and shaping entry.

#![cfg_attr(not(feature = "text-runtime"), allow(dead_code))]
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(feature = "text-runtime")]
use parley::fontique::{Blob, Collection, CollectionOptions};
#[cfg(feature = "text-runtime")]
use parley::FontContext;
use rustc_hash::FxHashMap;

#[cfg(feature = "text-runtime")]
use crate::text::config::TextShapeParams;
#[cfg(feature = "text-runtime")]
use crate::text::glyph::GlyphKey;
use crate::text::layout::TextLayout;
#[cfg(feature = "text-runtime")]
use crate::text::overflow::{truncate_to_lines, TextOverflow};
#[cfg(feature = "text-runtime")]
use crate::text::shape::shape_text;

/// Raster identity for one shaped glyph behind an opaque [`GlyphKey`].
///
/// The same key always maps to the same entry: shaping is deterministic for
/// identical inputs. Entries are stamped with the frame epoch on insert and
/// on every raster-path read; past the sweep threshold, entries unused for
/// longer than [`KEY_MAP_SWEEP_FRAMES`] frames are dropped (see `runs.rs`).
/// A reshaped layout re-inserts its keys deterministically, so eviction only
/// costs one re-insert on the next reshape.
#[cfg(feature = "text-runtime")]
#[derive(Clone)]
pub(crate) struct RasterKey {
    /// Shareable font binary the glyph was shaped from.
    pub font: parley::FontData,
    /// Resolved normalized variation coordinates (variable-font instance).
    pub coords: Vec<i16>,
    /// Frame epoch of the last shaping/raster touch (generational sweep).
    pub last_used: u64,
}

/// Frame clock for `key_map` LRU epochs: bumped once per frame by the
/// runtime (see `TextContext::tick_resize_hint`). A static keeps the map
/// self-contained — shaping runs on worker threads without a context
/// handle, and the epoch only needs monotonic order.
static KEY_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Current frame epoch for `RasterKey::last_used` stamping.
pub(crate) fn key_epoch() -> u64 {
    KEY_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

/// Advances the frame epoch. Called once per frame.
pub(crate) fn tick_key_epoch() {
    KEY_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// `key_map` sweep trigger: past this many distinct glyph entries, the
/// generational sweep drops entries unused for [`KEY_MAP_SWEEP_FRAMES`].
pub(crate) const KEY_MAP_SWEEP_THRESHOLD: usize = 16384;

/// `key_map` sweep staleness: entries untouched for more frames than this
/// are swept once the map crosses [`KEY_MAP_SWEEP_THRESHOLD`].
pub(crate) const KEY_MAP_SWEEP_FRAMES: u64 = 300;

/// Style inputs that determine family resolution: same key, same faces.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ResolvedStyleKey {
    pub font: Option<u32>,
    pub family: Option<String>,
}

/// Production text layout shaper wrapping Parley with zero system font scanning.
#[cfg(feature = "text-runtime")]
#[derive(Clone)]
pub struct ParleyEngine {
    pub(crate) font_ctx: Arc<Mutex<FontContext>>,
    /// Glyph raster identity side table. Insert-first: entries are stamped
    /// with the frame epoch on insert and read, and a generational sweep
    /// (triggered past [`KEY_MAP_SWEEP_THRESHOLD`] in `runs.rs`) drops
    /// entries unused for [`KEY_MAP_SWEEP_FRAMES`] frames. Raster paths
    /// (`raster_glyph_exact`, `raster_inner`) skip glyphs whose key is
    /// absent, and a reshaped layout re-inserts its keys deterministically
    /// via `or_insert_with` — eviction costs at most one re-insert per key
    /// on the next reshape, no separate ref-counting needed. Entries are
    /// small (~1 Arc + 8 B + coords vec, typically <100 B); the sweep bounds
    /// cardinality where the 64k tripwire in `glyph_coords` used to only
    /// watch it.
    pub(crate) key_map: Arc<Mutex<HashMap<GlyphKey, RasterKey>>>,
    pub(crate) blob_families: Arc<Mutex<Vec<Vec<String>>>>,
    /// Declared family name → the family the loaded face belongs to. A face's
    /// `name` table is the name its designer chose; a call site that loads bytes
    /// under a name of its own (`App::config().font("Commit Mono", …)`) declares
    /// the spelling `font-family` will use, and this is where that declaration
    /// lands. Empty for faces loaded without one — then the `name` table is the
    /// only spelling, which is what `load_font(bytes)` means.
    pub(crate) declared_families: Arc<Mutex<FxHashMap<String, String>>>,
    /// Registration blob id → blob index: O(1) font resolution without memcmp.
    pub(crate) blob_ids: Arc<Mutex<FxHashMap<u64, usize>>>,
    /// Family resolution hoisted out of the per-string shaping path.
    pub(crate) resolved_styles: Arc<Mutex<FxHashMap<ResolvedStyleKey, Option<String>>>>,
    /// Raw font binaries by registration index, shared with `TextContext::font_data`.
    pub(crate) font_blobs: Arc<Mutex<Vec<Arc<Vec<u8>>>>>,
    /// Per-family `opsz` axis range `(min, max)`, cached out of the shaping
    /// path. Families are bounded (loaded blobs × their declared names), so
    /// the cache is uncapped.
    opsz_ranges: Arc<Mutex<OpszRangeMap>>,
}

#[cfg(feature = "text-runtime")]
type OpszRangeMap = FxHashMap<String, Option<(f32, f32)>>;

#[cfg(feature = "text-runtime")]
impl ParleyEngine {
    /// Constructs a clean shaper with an empty font database for 0.00ms boot time.
    #[cfg(feature = "text-runtime")]
    pub fn new() -> Self {
        let collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        Self {
            font_ctx: Arc::new(Mutex::new(FontContext {
                collection,
                source_cache: Default::default(),
            })),
            key_map: Arc::new(Mutex::new(HashMap::with_capacity(2048))),
            blob_families: Arc::new(Mutex::new(Vec::new())),
            declared_families: Arc::new(Mutex::new(FxHashMap::default())),
            blob_ids: Arc::new(Mutex::new(FxHashMap::default())),
            resolved_styles: Arc::new(Mutex::new(FxHashMap::default())),
            font_blobs: Arc::new(Mutex::new(Vec::new())),
            opsz_ranges: Arc::new(Mutex::new(FxHashMap::default())),
        }
    }

    /// Loads TrueType/OpenType font bytes and records the blob's family names.
    pub fn load_font(&self, bytes: &[u8], blob_index: usize) {
        self.load_font_blob(Arc::new(bytes.to_vec()), blob_index);
    }

    /// Loads a font from a shared byte buffer, retaining only that buffer in
    /// the Parley collection. The same `Arc` can be shared by `TextContext`
    /// so the font is not copied twice per load.
    pub fn load_font_blob(&self, bytes: Arc<Vec<u8>>, blob_index: usize) {
        self.load_font_blob_as(bytes, blob_index, None);
    }

    /// [`load_font_blob`](Self::load_font_blob), with a family name declared by
    /// the call site.
    ///
    /// The face lands in the collection under its own `name` table either way;
    /// `name` adds a second spelling — the one the caller chose — that
    /// `font-family` resolves through [`declared_families`](Self). A declared
    /// name wins over a `name` table that spells it too: the caller's word is
    /// the one they will write at the call site.
    pub fn load_font_blob_as(&self, bytes: Arc<Vec<u8>>, blob_index: usize, name: Option<&str>) {
        let blob = Blob::new(bytes);
        let blob_id = blob.id();
        let families = {
            let mut fcx = self.font_ctx.lock();
            let infos = fcx.collection.register_fonts(blob, None);
            let mut names = Vec::new();
            for (family_id, _) in &infos {
                if let Some(name) = fcx.collection.family_name(*family_id) {
                    names.push(name.to_string());
                }
            }
            names
        };
        // A name declared for a face we could not read a family out of would never resolve;
        // dropping it keeps the map a pure index into the collection.
        if let Some(declared) = name {
            if let Some(canonical) = families.first() {
                self.declared_families
                    .lock()
                    .insert(declared.to_string(), canonical.clone());
            }
        }
        // Everything the engine derived from its faces is keyed by *family name*, and a load is
        // how a name's face changes — a hot-reloaded file, a second face registered under a spelling
        // already in use, a font that arrives after the first view built. Resolution and the
        // per-family `opsz` range both describe the family as it was before this call, so both are
        // dropped here rather than spoiling one lookup each (A19). Bootstrap loads before any view
        // builds, so this clearing costs a miss once, not a per-frame cost.
        self.forget_resolved_families();
        let mut map = self.blob_families.lock();
        while map.len() <= blob_index {
            map.push(Vec::new());
        }
        map[blob_index] = families;
        self.blob_ids.lock().insert(blob_id, blob_index);
    }

    /// Resolves the requested family name, preferring an explicit family (a name
    /// a call site declared, then a family the collection knows), then the
    /// `FontId` blob's first family, then the first registered family.
    ///
    /// Resolution depends only on style inputs (not on the string), so it is
    /// cached per style: hundreds of labels in one style scan the collection
    /// once instead of once per string.
    ///
    /// Takes the font collection by mutable reference: callers pass the
    /// context they already hold (shared guard or worker-local clone) so this
    /// never nests a collection lock inside itself — `std::Mutex` is not
    /// reentrant and that nesting self-deadlocks.
    pub(crate) fn resolve_family(
        &self,
        fcx: &mut FontContext,
        font: Option<crate::text::fonts::FontId>,
        family: Option<&str>,
    ) -> Option<String> {
        let style_key = ResolvedStyleKey {
            font: font.map(|f| f.0),
            family: family.map(str::to_string),
        };
        if let Some(hit) = self.resolved_styles.lock().get(&style_key) {
            return hit.clone();
        }
        let resolved = Self::resolve_family_uncached(self, fcx, font, family);
        // Styles in flight are bounded (fonts x families actually used); skip
        // caching past the cap rather than thrashing it.
        let mut cache = self.resolved_styles.lock();
        if cache.len() < 256 {
            cache.insert(style_key, resolved.clone());
        } else {
            // Tripwire: >256 distinct font/family styles means the style
            // identity is varying per string (e.g. generated family names) —
            // every miss pays a full collection scan. Warn once, keep working.
            static WARNED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                tracing::warn!(
                    "resolved_styles past 256 entries: style identity varying per string, audit family/font inputs (further warnings silent)"
                );
            }
        }
        resolved
    }

    /// Uncached family resolution against the given font collection.
    fn resolve_family_uncached(
        &self,
        fcx: &mut FontContext,
        font: Option<crate::text::fonts::FontId>,
        family: Option<&str>,
    ) -> Option<String> {
        if let Some(name) = family {
            // A declared name first: it is the caller's word for the face, so it is the one a
            // `font-family` in their view will spell.
            if let Some(canonical) = self.declared_families.lock().get(name).cloned() {
                if fcx.collection.family_id(&canonical).is_some() {
                    return Some(canonical);
                }
            }
            if fcx.collection.family_id(name).is_some() {
                return Some(name.to_string());
            }
        }
        if let Some(crate::text::fonts::FontId(id)) = font {
            if let Some(names) = self.blob_families.lock().get(id as usize) {
                if let Some(first) = names.first() {
                    return Some(first.clone());
                }
            }
        }
        fcx.collection
            .family_names()
            .map(|name| name.to_string())
            .next()
    }

    /// Drops everything derived from the faces the collection held.
    ///
    /// Family resolution and the `opsz` range are both keyed by the family *name* the caller writes,
    /// which a font load does not change — so they survive a reload as a stale answer about a face
    /// that is no longer there. The shaped-layout cache is the same question one layer up and is
    /// dropped by its owner (`TextContext`), because it caches across the whole shaping path.
    pub(crate) fn forget_resolved_families(&self) {
        self.resolved_styles.lock().clear();
        self.opsz_ranges.lock().clear();
    }

    /// The resolved family's `opsz` (optical size) axis range, cached per
    /// family name.
    ///
    /// Checked against the family's default face: variable fonts expose the
    /// same axis set across their instance range, so the default face's axes
    /// answer for every weight/style the family resolves to. `None` when the
    /// family is absent or its faces carry no `opsz` axis — automatic
    /// optical sizing needs a concrete face to bind to.
    pub(crate) fn family_opsz_range(
        &self,
        fcx: &mut FontContext,
        family: Option<&str>,
    ) -> Option<(f32, f32)> {
        let name = family?;
        if let Some(hit) = self.opsz_ranges.lock().get(name) {
            return *hit;
        }
        let range = fcx
            .collection
            .family_id(name)
            .and_then(|id| fcx.collection.family(id))
            .and_then(|fam| fam.default_font().cloned())
            .and_then(|font| {
                font.axes()
                    .iter()
                    .find(|a| a.tag.to_be_bytes() == *b"opsz")
                    .map(|a| (a.min, a.max))
            });
        self.opsz_ranges
            .lock()
            .insert(name.to_string(), range);
        range
    }
}

#[cfg(feature = "text-runtime")]
impl Default for ParleyEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "text-runtime")]
impl ParleyEngine {
    /// Shapes against the shared font context (single-shape callers).
    pub fn shape(&self, params: TextShapeParams) -> TextLayout {
        let mut fcx = self.font_ctx.lock();
        self.shape_with(&mut fcx, params)
    }
}

#[cfg(feature = "text-runtime")]
impl ParleyEngine {
    /// Shapes against an explicitly provided font context.
    ///
    /// Single-shape callers pass the shared collection under its lock (see
    /// `TextShaper::shape`); batch workers pass a thread-local clone so
    /// shaping parallelizes instead of convoying on one mutex.
    pub(crate) fn shape_with(&self, fcx: &mut FontContext, params: TextShapeParams) -> TextLayout {
        let layout = shape_text(self, fcx, params.text, &params);
        if let (TextOverflow::Ellipsis, Some(max_lines)) = (params.overflow, params.max_lines) {
            let budget = max_lines.max(1) as usize;
            if layout.lines.len() > budget {
                return truncate_to_lines(&params, layout, budget, |text| {
                    shape_text(self, fcx, text, &params)
                });
            }
        }
        layout
    }
}

// ── Stub engine when `text-runtime` is off ──────────────────────────────
// Same public shape as the Parley engine (fields, constructors, shaper
// trait) so layout, caches, and backends compile unchanged. Shaping yields
// empty layouts; glyph rasterization yields nothing (see context.rs stubs).

#[cfg(not(feature = "text-runtime"))]
#[derive(Clone, Debug, Default)]
pub(crate) struct StubFontData;

#[cfg(not(feature = "text-runtime"))]
#[derive(Clone)]
pub(crate) struct RasterKey {
    pub font: StubFontData,
    pub coords: Vec<i16>,
    /// Frame epoch of the last touch (parity with the runtime struct).
    pub last_used: u64,
}

/// Stub shaper: font database accepts loads (indexes retained for
/// `font_data`) but shaping always yields an empty layout.
#[cfg(not(feature = "text-runtime"))]
#[derive(Clone)]
pub struct ParleyEngine {
    pub(crate) font_ctx: Arc<Mutex<()>>,
    pub(crate) key_map: Arc<Mutex<HashMap<crate::text::glyph::GlyphKey, RasterKey>>>,
    pub(crate) blob_families: Arc<Mutex<Vec<Vec<String>>>>,
    pub(crate) blob_ids: Arc<Mutex<FxHashMap<u64, usize>>>,
    pub(crate) resolved_styles: Arc<Mutex<FxHashMap<ResolvedStyleKey, Option<String>>>>,
    pub(crate) font_blobs: Arc<Mutex<Vec<Arc<Vec<u8>>>>>,
}

#[cfg(not(feature = "text-runtime"))]
impl ParleyEngine {
    pub fn new() -> Self {
        Self {
            font_ctx: Arc::new(Mutex::new(())),
            key_map: Arc::new(Mutex::new(HashMap::new())),
            blob_families: Arc::new(Mutex::new(Vec::new())),
            blob_ids: Arc::new(Mutex::new(FxHashMap::default())),
            resolved_styles: Arc::new(Mutex::new(FxHashMap::default())),
            font_blobs: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn load_font(&self, bytes: &[u8], blob_index: usize) {
        drop(bytes);
        self.load_font_blob(Arc::new(Vec::new()), blob_index);
    }

    /// Stub counterpart: retain the buffer slot without Parley collection state.
    pub fn load_font_blob(&self, bytes: Arc<Vec<u8>>, blob_index: usize) {
        self.load_font_blob_as(bytes, blob_index, None);
    }

    /// Stub counterpart: there is no collection to declare a family in.
    pub fn load_font_blob_as(&self, bytes: Arc<Vec<u8>>, blob_index: usize, _name: Option<&str>) {
        let mut map = self.blob_families.lock();
        while map.len() <= blob_index {
            map.push(Vec::new());
        }
        map[blob_index] = Vec::new();
        let id = {
            use std::hash::{Hash, Hasher};
            let mut h = rustc_hash::FxHasher::default();
            bytes.len().hash(&mut h);
            bytes.get(..64).hash(&mut h);
            h.finish()
        };
        self.blob_ids.lock().insert(id, blob_index);
        self.font_blobs.lock().push(bytes);
    }

    pub(crate) fn resolve_family(
        &self,
        _fcx: &mut (),
        _font: Option<crate::text::fonts::FontId>,
        _family: Option<&str>,
    ) -> Option<String> {
        None
    }

    pub(crate) fn shape_with(
        &self,
        _fcx: &mut (),
        _params: crate::text::config::TextShapeParams,
    ) -> TextLayout {
        TextLayout::new(Vec::new(), riode_core::foundation::IntrinsicSize::default())
    }
}

#[cfg(not(feature = "text-runtime"))]
impl Default for ParleyEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(feature = "text-runtime"))]
impl ParleyEngine {
    /// Stub shaping: content measures empty (no Parley in this build).
    pub fn shape(&self, _params: crate::text::config::TextShapeParams) -> TextLayout {
        TextLayout::new(Vec::new(), riode_core::foundation::IntrinsicSize::default())
    }
}
