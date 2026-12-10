// Single responsibility: Converting Parley layout lines into Aurora shaped lines.

#![cfg_attr(not(feature = "text-runtime"), allow(dead_code))]
use crate::text::engine::{
    key_epoch, ParleyEngine, RasterKey, KEY_MAP_SWEEP_FRAMES, KEY_MAP_SWEEP_THRESHOLD,
};
use crate::text::glyph::{GlyphKey, ShapedGlyph, ShapedLine};
#[cfg(feature = "text-runtime")]
use parley::{Layout, PositionedLayoutItem};
use riode_core::foundation::Point;
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use std::hash::{Hash, Hasher};
#[cfg(feature = "text-runtime")]
#[cfg(feature = "text-runtime")]
use std::sync::Arc;

/// Pending raster-key insert, collected lock-free and flushed in one batch.
#[cfg(feature = "text-runtime")]
struct PendingKey {
    key: GlyphKey,
    font: parley::FontData,
    coords: Vec<i16>,
}

/// Converts the layout's lines into shaped lines with one entry per visual line.
///
/// Runs inside a Parley line are merged: selection, decoration, and ellipsis
/// code all treat a visual line as one glyph sequence keyed by cluster bytes.
#[cfg(feature = "text-runtime")]
fn flush_keys(engine: &ParleyEngine, pending: Vec<PendingKey>) {
    if pending.is_empty() {
        return;
    }
    let mut key_map = engine.key_map.lock();
    for p in pending {
        key_map.entry(p.key).or_insert_with(|| RasterKey {
            font: p.font,
            coords: p.coords,
            last_used: key_epoch(),
        });
    }
    if key_map.len() > KEY_MAP_SWEEP_THRESHOLD {
        let now = key_epoch();
        let before = key_map.len();
        key_map.retain(|_, rk| now.saturating_sub(rk.last_used) <= KEY_MAP_SWEEP_FRAMES);
        let swept = before - key_map.len();
        if swept > 0 {
            tracing::info!(swept, remaining = key_map.len(), "key_map epoch sweep");
        }
    }
}

/// Re-stacks the shaped lines onto one uniform line box each.
///
/// The line *count* is the shaper's answer and is left alone. Parley emits exactly one visual line
/// per source line — `breaks + 1` — measured rather than assumed: `"a\n\n"` shapes to three lines,
/// not two. This used to collapse runs of empty lines "around explicit breaks" instead, which made a
/// deliberate blank line and a trailing newline the same shape and lost both: two blank lines painted
/// as one, and a paragraph of three newlines painted as a single line box. That is a source-to-screen
/// round trip that drops what the source said (T05), so the collapse is gone; only the geometry stays.
///
/// The geometry is what the rest of the pipeline needs: selection math is `y / line_height`, so every
/// line gets `idx * line_height` as its top, its glyphs move with it, and the per-line baseline offset
/// survives the move.
#[cfg(feature = "text-runtime")]
fn restack_lines(lines: Vec<ShapedLine>, line_height: f32) -> (Vec<ShapedLine>, f32) {
    let mut kept: Vec<ShapedLine> = lines;
    let kept_off: Vec<f32> = kept
        .iter()
        .map(|line| line_off(line_height, line))
        .collect();
    for (idx, (line, off)) in kept.iter_mut().zip(kept_off.iter()).enumerate() {
        let new_top = idx as f32 * line_height;
        let old_top = line.baseline - off;
        let dy = new_top - old_top;
        if dy != 0.0 {
            for g in &mut line.glyphs {
                g.point.y += dy;
            }
        }
        line.baseline = new_top + off;
        line.height = line_height;
    }
    let max_line_w = kept.iter().fold(0.0f32, |m, l| m.max(l.width));
    (kept, max_line_w)
}

/// The palette a run paints with: the base ink and the styled ranges over
/// it (T5.3).
pub(crate) struct SpanPalette<'a> {
    pub base: riode_core::foundation::Color,
    pub spans: &'a [crate::text::config::TextSpan],
}

/// What one extraction reads: the Parley layout and the geometry/palette it
/// is projected with. One struct so the fn takes two arguments.
#[cfg(feature = "text-runtime")]
pub(crate) struct Extraction<'a> {
    pub layout: &'a Layout<()>,
    pub text: &'a str,
    pub line_height: f32,
    pub font_size: f32,
    pub palette: &'a SpanPalette<'a>,
}

#[cfg(feature = "text-runtime")]
pub(crate) fn extract_lines(engine: &ParleyEngine, x: &Extraction<'_>) -> (Vec<ShapedLine>, f32) {
    let layout = x.layout;
    let text = x.text;
    let line_height = x.line_height;
    let font_size = x.font_size;
    let base_color = x.palette.base;
    let spans = x.palette.spans;
    // Byte offset -> foreground colour: the owning span's, or the base's.
    // Clusters are byte offsets into `text`, so the lookup is the span range
    // test and nothing else (T5.3). Later spans win, so the search is a
    // reverse find.
    let color_at = |cluster: usize| {
        spans
            .iter()
            .rev()
            .find(|span| {
                span.color.is_some() && cluster >= span.start && cluster < span.end
            })
            .and_then(|span| span.color)
            .unwrap_or(base_color)
    };
    let mut lines = Vec::new();
    let mut max_line_w = 0.0f32;
    // Raster inserts are collected lock-free and flushed once at the end, so
    // the shared map is held for a single batch insert instead of the whole
    // extraction (hashing, blob resolve, glyph pushes all run unlocked).
    let mut pending: Vec<PendingKey> = Vec::new();
    // Keys already queued in this extraction: repeated glyphs (every second
    // 'e') skip the FontData clone and coords allocation, not just the insert.
    let mut queued: FxHashSet<GlyphKey> = FxHashSet::default();
    // Blob lookup per shaped font, hoisted out of the per-glyph path: runs are
    // usually single-font, so the id-map hit below runs once per run.
    let mut blob_cache: FxHashMap<BlobCacheKey, usize> = FxHashMap::default();

    for (line_idx, line) in layout.lines().enumerate() {
        // Uniform line boxes stacked from zero, matching the old cosmic
        // rhythm: selection math divides y by the line height.
        let line_top = line_idx as f32 * line_height;
        let baseline = line_top + line.metrics().baseline;

        // Cluster byte offsets per run in visual glyph order. Glyph runs split
        // runs at style boundaries, so the flattened glyph sequence of a run
        // is re-keyed here and consumed positionally below.
        let mut run_clusters: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        for run in line.runs() {
            let mut starts = Vec::new();
            for cluster in run.visual_clusters() {
                let start = cluster.text_range().start;
                starts.extend(cluster.glyphs().map(|_| start));
            }
            run_clusters.insert(u32::try_from(run.index()).unwrap_or(u32::MAX), starts);
        }
        let mut consumed: FxHashMap<u32, usize> = FxHashMap::default();

        let mut glyphs = Vec::new();
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let run_idx = u32::try_from(run.index()).unwrap_or(u32::MAX);
            // Quantized raster identity (see `raster_size_bits`); shaping and
            // layout keep full precision.
            let font_size_bits = raster_size_bits(run.font_size());
            let coords = run.normalized_coords();
            let blob = blob_for_font(engine, &mut blob_cache, run.font());
            let starts: &[usize] = run_clusters.get(&run_idx).map_or(&[], Vec::as_slice);
            let mut pos = consumed.get(&run_idx).copied().unwrap_or(0);
            for g in glyph_run.positioned_glyphs() {
                let cluster = starts.get(pos).copied().unwrap_or(0);
                pos += 1;

                // Raster identity: (font, glyph, size, variation instance).
                // Shaping is deterministic, so identical inputs share one key.
                // The blob id is stable per registered font; the face index
                // disambiguates collections packed in one binary.
                let mut hasher = FxHasher::default();
                run.font().data.id().hash(&mut hasher);
                run.font().index.hash(&mut hasher);
                g.id.hash(&mut hasher);
                font_size_bits.hash(&mut hasher);
                coords.hash(&mut hasher);
                let opaque_key = GlyphKey(hasher.finish());
                if queued.insert(opaque_key) {
                    pending.push(PendingKey {
                        key: opaque_key,
                        font: run.font().clone(),
                        coords: coords.to_vec(),
                    });
                }

                glyphs.push(ShapedGlyph {
                    glyph_id: g.id,
                    point: Point::new(g.x, line_top + g.y),
                    advance: g.advance,
                    size: run.font_size(),
                    cluster,
                    cache_key: opaque_key,
                    font_blob: blob,
                    color: color_at(cluster),
                });
            }
            consumed.insert(run_idx, pos);
        }

        let width = line_content_width(&glyphs, text);
        max_line_w = max_line_w.max(width);
        lines.push(ShapedLine::new(
            glyphs,
            width,
            line_height,
            baseline,
            font_size,
        ));
    }

    flush_keys(engine, pending);

    // Every line the shaper reported is a line the source wrote — none is dropped, and the geometry
    // is re-stacked so selection math (`y / line_height`) stays exact. See `restack_lines`.
    let (lines, restacked_width) = restack_lines(lines, line_height);
    max_line_w = restacked_width;

    (lines, max_line_w)
}

/// Offset of `baseline` inside its uniform line box.
#[cfg(feature = "text-runtime")]
fn line_off(line_height: f32, line: &ShapedLine) -> f32 {
    let lh = line_height.max(1e-6);
    let off = line.baseline - (line.baseline / lh).floor() * lh;
    if off.is_finite() && off >= 0.0 && off <= line_height {
        off
    } else {
        line_height * 0.8
    }
}

/// Raster size quantum: 1/64px, as raw bits for cache identity.
///
/// Exact float sizes would mint a distinct bitmap per animation frame and flip
/// hinting on/off as sizes jitter across the cutoff. Coverage is
/// size-sensitive so the quantum is finer than the shape cache's 1/16px, but
/// 1/64px (0.016px) is far below visibility. Glyph advances and positions
/// keep full precision — only the raster identity is quantized.
#[cfg(feature = "text-runtime")]
pub(crate) fn raster_size_bits(size: f32) -> u32 {
    if !size.is_finite() || size <= 0.0 {
        return size.to_bits();
    }
    ((size * 64.0).round() / 64.0).to_bits()
}

/// Key for the per-run blob lookup: identity of the shared font resource.
#[derive(Clone, PartialEq, Eq, Hash)]
struct BlobCacheKey {
    id: u64,
    index: u32,
}

/// Resolves the shaped font to a `TextContext` blob index for the vello path.
///
/// The registration blob id map answers in O(1); the byte comparison below
/// only runs when fontique re-wrapped the blob (unknown fonts fall back to
/// blob zero, mirroring the old single-blob assumption).
#[cfg(feature = "text-runtime")]
fn blob_for_font(
    engine: &ParleyEngine,
    cache: &mut FxHashMap<BlobCacheKey, usize>,
    font: &parley::FontData,
) -> usize {
    // Blob ids are stable per registered font binary.
    let key = BlobCacheKey {
        id: font.data.id(),
        index: font.index,
    };
    if let Some(blob) = cache.get(&key) {
        return *blob;
    }
    // O(1) registration lookup first. The byte comparison fallback runs with
    // no other map held: holding `blob_ids` across the `font_blobs` lock
    // would invert the order `load_font` uses and risk deadlock.
    if let Some(blob) = engine.blob_ids.lock().get(&key.id).copied() {
        cache.insert(key, blob);
        return blob;
    }
    let bytes: &[u8] = font.data.data();
    let blob = engine
        .font_blobs
        .lock()
        .iter()
        .position(|b| b.as_slice() == bytes)
        .unwrap_or(0);
    cache.insert(key, blob);
    blob
}

/// Content width of a line: trailing whitespace advances are trimmed so
/// centering and wrap-budget checks ignore the break opportunity's space.
#[cfg(feature = "text-runtime")]
fn line_content_width(glyphs: &[ShapedGlyph], text: &str) -> f32 {
    let mut width = 0.0f32;
    for g in glyphs {
        width = width.max(g.point.x + g.advance);
    }
    // Walk back over trailing whitespace clusters; the first non-space glyph
    // ends the content.
    let bytes = text.as_bytes();
    let mut end = width;
    for g in glyphs.iter().rev() {
        let is_ws = matches!(bytes.get(g.cluster), Some(b) if b.is_ascii_whitespace());
        if !is_ws {
            break;
        }
        end = end.min(g.point.x);
    }
    end
}

/// Projects final shaped lines into the scene-side glyph run.
///
/// Built ONCE at shape time and carried inside the [`TextLayout`]: the `Arc`
/// allocation identity is what scene-command hashing and the engines' motion
/// inference key on, so a per-paint rebuild would defeat every cache.
#[cfg(feature = "text-runtime")]
pub(crate) fn build_glyph_run(
    engine: &ParleyEngine,
    lines: &[ShapedLine],
) -> Arc<riode_core::scene::glyph::GlyphRun> {
    build_glyph_run_if(engine, lines, |_| true)
}

/// The subset of the run one colour paints: the scene command carries a
/// single colour, so a multi-colour paragraph paints one command per colour,
/// each with only its glyphs (T5.3).
#[cfg(feature = "text-runtime")]
pub(crate) fn build_glyph_run_if(
    engine: &ParleyEngine,
    lines: &[ShapedLine],
    paint: impl Fn(&ShapedGlyph) -> bool,
) -> Arc<riode_core::scene::glyph::GlyphRun> {
    use riode_core::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};

    let mut fonts: Vec<FontRef> = Vec::new();
    let mut out_lines = Vec::with_capacity(lines.len());
    for line in lines {
        let mut glyphs = Vec::with_capacity(line.glyphs.len());
        for g in &line.glyphs {
            if !paint(g) {
                continue;
            }
            // Resolve this glyph's (blob, coords) once, reusing a font entry
            // when a previous glyph already grouped the same identity.
            let resolved = {
                let blobs = engine.font_blobs.lock();
                let bytes = blobs.get(g.font_blob).cloned();
                let coords = engine
                    .key_map
                    .lock()
                    .get(&g.cache_key)
                    .map(|rk| (rk.font.index, rk.coords.clone()));
                bytes.zip(coords)
            };
            let font_idx = match resolved {
                Some((bytes, (face, coords))) => {
                    let existing = fonts.iter().position(|f| {
                        Arc::ptr_eq(&f.data.bytes, &bytes)
                            && f.data.index == face
                            && f.coords.as_ref() == coords.as_slice()
                    });
                    let idx = match existing {
                        Some(i) => i,
                        None => {
                            let data = Arc::new(FontData {
                                family: String::new(),
                                bytes,
                                index: face,
                            });
                            fonts.push(FontRef {
                                data,
                                coords: Arc::from(coords.into_boxed_slice()),
                            });
                            fonts.len() - 1
                        }
                    };
                    u16::try_from(idx).unwrap_or(u16::MAX)
                }
                None => u16::MAX, // unresolvable: the renderer skips the glyph
            };
            glyphs.push(GlyphPoint {
                id: g.glyph_id,
                x: g.point.x,
                y: g.point.y,
                size: g.size,
                font: font_idx,
            });
        }
        out_lines.push(GlyphLine {
            font_size: line.font_size,
            align_offset: line.align_offset,
            glyphs,
        });
    }
    Arc::new(GlyphRun {
        fonts,
        lines: out_lines,
    })
}

// The probes shape real text and read the shaper's line breaks, so they are text-runtime tests:
// under the stub there is no line to break, and asserting about one would be asserting about the
// stub rather than about the pipeline.
#[cfg(all(test, feature = "text-runtime"))]
#[path = "blank_line_tests.rs"]
mod blank_line_tests;
