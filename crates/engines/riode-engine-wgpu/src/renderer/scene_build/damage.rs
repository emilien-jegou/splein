// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// Whether this chunk holds a layer whose output depends on texels it does not own.
///
/// Two kinds, and the second one was missing:
///
/// - a pass that samples the parent capture (`LayerPaint::reads_backdrop`) reads backdrop outside
///   the layer's own box — a frost kernel taps past the silhouette, a lens compresses the
///   surroundings into its rim band;
/// - a pass that samples its own content at a distance reads neighbouring *content* texels. The
///   content target is cleared to transparent everywhere at `BeginLayer` and painted only under the
///   current clip, so a partial repaint leaves the sampled neighbours transparent where a full
///   redraw had content. The difference lands on pixels *inside* the clip, and nothing else in the
///   engine noticed it.
///
/// Both are declared through `Pass::reach`, so both are one question here: does anything in this
/// chunk read at a distance? `tests/damage_content_reach.rs` is the probe for the second kind.
pub(crate) fn reads_at_a_distance(chunk: &riode::scene::SceneChunk) -> bool {
    chunk.commands.iter().any(|command| match command {
        SceneCommand::BeginLayer { extent, paint, .. } => {
            if paint.reads_backdrop() {
                return true;
            }
            let geo = Geo::new(extent.width, extent.height, [0.0; 4], 0.0);
            let insets = paint.sampling_insets(&geo);
            insets != Outsets::ZERO
        }
        _ => false,
    })
}

/// Widens `damage` to the bounds of every chunk this frame replays unclipped.
///
/// A chunk holding a distance-reading layer is rebuilt whole, so its entire bounds repaint — and
/// repainting an effect layer composites it over whatever its parent target still holds. Unless the
/// erase covers those bounds too, every such layer blends over its own previous output and the
/// content accumulates: translucent text darkens, glass turns opaque. Expanding the damage keeps
/// the erased set and the repainted set equal.
///
/// **The unit is the chunk, and that is deliberate.** A narrower version of this — widen to each
/// layer's own box, or to the box grown by its declared sampling reach — repainted far less and
/// looked correct in a probe, and it broke every demo: a hole appears in the frame as soon as the
/// damage plan misses a region, because the backdrop an effect samples is then a mixture of this
/// frame and the last one. The engine is not entitled to assume the plan is complete (an animated
/// element's previous bounds depend on the diff, retained-layer bookkeeping and scroll shifts all
/// landing together), and nothing measured said the repaint was the bottleneck. Repainting a
/// viewport-sized chunk costs a fraction of a millisecond; a stale frame costs the product.
pub(crate) fn expand_unclipped_rebuilds(scene: &Scene, damage: &mut DamageRegion) {
    loop {
        let mut grew = false;
        for chunk in &scene.chunks {
            if !reads_at_a_distance(chunk) {
                continue;
            }
            let known = damage.rects();
            if known.iter().any(|rect| rect.contains_rect(&chunk.bounds)) {
                continue;
            }
            if known.iter().any(|rect| rect.overlaps(&chunk.bounds)) {
                damage.push(chunk.bounds);
                grew = true;
            }
        }
        if !grew {
            return;
        }
    }
}

/// The clips this chunk should be rasterized under this frame.
///
/// A distance-reading chunk gets no scissor at all. Its layer targets are cleared and painted
/// inside the same clip the rest of the frame uses, so clipping them is only safe if every texel
/// they sample is either inside the clip or known to be untouched — and that "known" is the
/// assumption above, which the demos falsify. The result is not subtle when it is wrong: an
/// incompletely populated capture shows up as a torn band across the effect, or as the trail of
/// whatever moved.
pub(super) fn repaint_clips(
    chunk: &riode::scene::SceneChunk,
    repaint: &DamageRegion,
    clear: bool,
) -> Vec<Option<ResolvedRect>> {
    if clear || reads_at_a_distance(chunk) {
        return vec![None];
    }
    repaint
        .rects()
        .iter()
        .filter_map(|rect| {
            let clip = chunk.bounds.intersect(rect);
            (!clip.is_empty()).then_some(Some(clip))
        })
        .collect()
}

pub(super) struct ChunkTrace {
    pub(super) selected: bool,
    pub(super) clear: bool,
    pub(super) hits_damage: bool,
    pub(super) hits_stale: bool,
}

pub(super) fn trace_chunk(index: usize, chunk: &riode::scene::SceneChunk, trace: ChunkTrace) {
    let ChunkTrace {
        selected,
        clear,
        hits_damage,
        hits_stale,
    } = trace;
    if !riode::runtime::frame_trace::enabled() {
        return;
    }
    let (materials, glyphs, images) = chunk.commands.iter().fold(
        (0usize, 0usize, 0usize),
        |(materials, glyphs, images), cmd| match cmd {
            SceneCommand::DrawSurface { .. } => (materials + 1, glyphs, images),
            SceneCommand::DrawGlyphs { .. } => (materials, glyphs + 1, images),
            SceneCommand::DrawImage { .. } => (materials, glyphs, images + 1),
            _ => (materials, glyphs, images),
        },
    );
    riode::runtime::frame_trace::event(
        "raster.chunk",
        format_args!(
            "index={index} owner={:?} selected={selected} clear={clear} damage={hits_damage} stale={hits_stale} fresh={} bounds={:?} clips={:?} draws=(mat:{materials},glyph:{glyphs},image:{images})",
            chunk.trace_owner,
            chunk.fresh,
            chunk.bounds,
            chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
        ),
    );
}
