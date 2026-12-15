// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// One layer in a chunk's op stream whose output depends on texels it does not own.
///
/// Two kinds, and the second one was missing until it broke a demo:
///
/// - a pass that samples the parent capture (`LayerPaint::reads_backdrop`) reads backdrop outside
///   the layer's own box — a frost kernel taps past the silhouette, a lens compresses the
///   surroundings into its rim band;
/// - a pass that samples its own content at a distance reads neighbouring *content* texels. The
///   content target is cleared to transparent everywhere at `BeginLayer` and painted only under the
///   current clip, so a partial repaint leaves the sampled neighbours transparent where a full
///   redraw had content. `tests/damage_content_reach.rs` is the probe for that one.
///
/// Both kinds are declared through `Pass::reach`, so both are one question here.
pub(crate) struct Dependency {
    /// The layer's paint box: the region its output covers, and the region its own content target
    /// is populated in.
    pub(crate) region: ResolvedRect,
    /// `region` grown by the passes' declared sampling reach: every texel whose change can alter
    /// this layer's output, and every texel it needs written before it runs.
    pub(crate) footprint: ResolvedRect,
    /// Whether any pass samples the parent capture, so the read reaches outside `region`.
    pub(crate) backdrop: bool,
    /// Whether the layer sits inside another layer, so the texture it samples is an intermediate
    /// this frame must paint rather than the frame target, which is loaded.
    pub(crate) nested: bool,
}

/// Every layer in `chunk` whose output reads texels beyond the fragment it writes, in paint order.
pub(crate) fn dependencies(chunk: &riode_core::scene::SceneChunk) -> Vec<Dependency> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    for command in chunk.commands.iter() {
        match command {
            SceneCommand::BeginLayer {
                rect,
                extent,
                paint,
                ..
            } => {
                let backdrop = paint.reads_backdrop();
                // The box, not the coverage quad: a pass resolves its geometry against the
                // element, and every reach is a distance from that edge.
                let geo = Geo::new([rect.width, rect.height], [0.0; 4], 0.0);
                let insets = paint.sampling_insets(&geo);
                if backdrop || insets != Outsets::ZERO {
                    let region = paint_box(extent);
                    found.push(Dependency {
                        region,
                        footprint: if insets == Outsets::ZERO {
                            region
                        } else {
                            extent.outset(insets)
                        },
                        backdrop,
                        nested: depth > 0,
                    });
                }
                depth += 1;
            }
            SceneCommand::EndLayer { .. } => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    found
}

/// Whether any layer in `chunk` reads a texel it does not write, or reconstructs from a grid it is
/// not on. The chunks that may be repainted under a damage scissor are exactly the other ones.
///
/// **The correctness argument, and why it is three conditions rather than one.** A layer's body
/// does not write the frame: it writes a **content target**, cleared to transparent over the whole
/// extent and handed to the composite. So a clipped repaint has to answer, for every fragment the
/// composite writes:
///
/// 1. *Write completeness* — the composite writes the same set of fragments a full redraw would.
///    True by construction: the composite runs under the same clip the body ran under, which is
///    `chunk ∩ damage`, and a full redraw's clip is `chunk ∩ everything`.
/// 2. *Read validity* — for each of those fragments, the texel the composite samples holds what a
///    full redraw would have put there. Inside the clip the body painted it this frame. Outside the
///    clip it holds the previous frame's content (the target is recycled, not cleared per repaint),
///    so condition 2 is exactly "the composite never samples outside the clip".
/// 3. *Erase parity* — the base quads that erase the frame before the replay cover every fragment
///    the replay blends into. With a scissor the repainted set is `chunk ∩ damage`, and the erase is
///    `damage`, so the containment is immediate; the whole-chunk arm needs the damage *expansion*
///    in [`expand_unclipped_rebuilds`] precisely because its repainted set is larger than `damage`.
///
/// Condition 2 fails four ways, and every one of them is decidable from the bundle:
///
/// - **A content read.** The composite samples the layer's own content texture. Stated by
///   `Needs::content`, and *not* by `Pass::reach`: a pass can read its content eight pixels away
///   and declare no reach at all, which is exactly what `tests/layer_body_complete.rs` was written
///   for. So the question is `LayerPaint::reads_content`, and a declared inset is a second, weaker
///   signal beside it rather than the answer.
/// - **A capture read.** `reads_backdrop` samples the *parent* target, whose contents outside the
///   damage are last frame's by definition. No scissor can make that read valid, because the
///   invalidity is in the parent, not in this chunk's intermediate.
/// - **An inward reach with no `content` need.** A pass can sample at a distance without reading
///   the content texture (nothing in the tree does today), so `sampling_insets` stays in the
///   predicate even though `reads_content` subsumes it for every shipped paint.
/// - **A resolution other than the frame's.** A `scaled-node` layer's composite reconstructs its
///   content with a bilinear tap *at the ratio*, so it reads the neighbouring texels of the content
///   grid even though no pass declared anything. At a clip edge those neighbours are stale, which is
///   a half-texel seam along the damage rather than a band — smaller, and just as wrong.
///
/// The first draft of this predicate had three of these four: it inferred "reads only its own
/// fragment" from "declares no inset", and `an_undeclared_content_reader_still_gets_its_whole_box`
/// failed on the first test run. That is the shape of the whole item — the declaration a renderer
/// leans on to narrow a repaint is the one an author forgets, so the predicate reads the *facts* a
/// pass cannot express by omission (`Needs`) rather than the numbers it can.
///
/// So the chunky rule is refined, not removed: a chunk holding a layer that states none of the four
/// is repainted under a scissor like any other chunk, and a chunk holding one that states any of
/// them is repainted whole. What the earlier attempt got wrong was narrowing *with* a dependency
/// present — widening to each layer's box or to its sampling footprint still hands the composite a
/// partial intermediate. Nothing here narrows a read; it only narrows a read that never left.
pub(crate) fn reads_beyond_its_output(chunk: &riode_core::scene::SceneChunk) -> bool {
    chunk.commands.iter().any(|command| match command {
        SceneCommand::BeginLayer { rect, paint, .. } => {
            // The box, not the coverage quad: a reach is a distance from the element's edge. A mask
            // that samples is folded into `sampling_insets`, and one that reads the capture into
            // `reads_backdrop`, so neither needs a door of its own here.
            let geo = Geo::new([rect.width, rect.height], [0.0; 4], 0.0);
            paint.reads_content()
                || paint.reads_backdrop()
                || paint.declares_resolution()
                || paint.sampling_insets(&geo) != Outsets::ZERO
        }
        _ => false,
    })
}

/// Every texel whose change can alter `chunk`'s output: its bounds, widened by each layer's
/// declared sampling reach.
///
/// This is the rect damage has to be tested against, and it is not `chunk.bounds`: a lens reads
/// its kernel's width outside its own box, so a change in that band changes what the lens paints
/// while touching nothing the chunk owns. Testing `bounds` alone is why the band under a card
/// could go stale while the card was never selected for repaint.
pub(crate) fn read_region(chunk: &riode_core::scene::SceneChunk) -> ResolvedRect {
    dependencies(chunk)
        .iter()
        .fold(chunk.bounds, |region, dependency| {
            region.union(&dependency.footprint)
        })
}

/// The paint box of a layer, floor/ceil-ed out to whole logical px so a fractional box cannot leave
/// its last column out of a scissor or a coverage test.
fn paint_box(extent: &ResolvedRect) -> ResolvedRect {
    ResolvedRect::builder()
        .x(extent.x.floor())
        .y(extent.y.floor())
        .width(extent.width.ceil())
        .height(extent.height.ceil())
        .build()
}

/// Widens `damage` to the bounds of every chunk this frame replays unclipped.
///
/// A chunk holding a distance-reading layer is rebuilt whole, so its entire bounds repaint — and
/// repainting an effect layer composites it over whatever its parent target still holds. Unless the
/// erase covers those bounds too, every such layer blends over its own previous output and the
/// content accumulates: translucent text darkens, a backdrop-reading layer turns opaque. Expanding
/// the damage keeps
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
///
/// **Progress is counted in chunks, never in "the region changed", and that is the whole
/// reason this is a worklist.** [`DamageRegion::push`] stores a rect as `(min_x, max_r −
/// min_x)`, and re-deriving `right()` as `x + width` in `f32` can land one ulp *short* of the
/// edge it was built from — around 0.0002 logical px for viewport-sized boxes. The chunk that
/// was just pushed is then still not `contains_rect`-covered while `overlaps` still matches it,
/// and since `push` is idempotent the identical bounds go in again on the next pass, forever:
/// one core at 100 %, no allocation, no panic, no log line, the frame never finishes and the
/// compositor offers to kill the window. Fractional card geometry makes it a coin flip, so
/// `glass.scenario.heavy` at 20 cards stalled while 12 cards was clean.
/// A chunk leaves the worklist on the first pass it is covered or pushed, and a pass that
/// removes nothing has reached the fixpoint, so this cannot spin on rounding.
pub(crate) fn expand_unclipped_rebuilds(scene: &Scene, damage: &mut DamageRegion) {
    let mut pending: Vec<usize> = (0..scene.len())
        .filter(|&index| reads_beyond_its_output(&scene[index]))
        .collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|&index| {
            let bounds = scene[index].bounds;
            // What the chunk *reads*, not what it owns: a reach extends the trigger, and the
            // repaint it triggers is still the chunk's own bounds.
            let reach = read_region(&scene[index]);
            let known = damage.rects();
            if known.iter().any(|rect| rect.contains_rect(&reach)) {
                return false;
            }
            if known.iter().any(|rect| rect.overlaps(&reach)) {
                damage.push(bounds);
                return false;
            }
            true
        });
        if pending.len() == before {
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
    chunk: &riode_core::scene::SceneChunk,
    repaint: &DamageRegion,
    clear: bool,
) -> Vec<Option<ResolvedRect>> {
    if clear || reads_beyond_its_output(chunk) {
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

pub(super) fn trace_chunk(index: usize, chunk: &riode_core::scene::SceneChunk, trace: ChunkTrace) {
    let ChunkTrace {
        selected,
        clear,
        hits_damage,
        hits_stale,
    } = trace;
    if !riode_core::runtime::frame_trace::enabled() {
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
    riode_core::runtime::frame_trace::event(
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

#[cfg(test)]
#[path = "damage_tests.rs"]
mod tests;
