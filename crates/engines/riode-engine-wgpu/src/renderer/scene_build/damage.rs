// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// One layer in a chunk's op stream whose output depends on texels it does not own.
pub(super) struct Dependency {
    /// The layer's paint box, in logical px: the region its own output covers, and the region
    /// its own content target is populated in.
    pub(super) region: ResolvedRect,
    /// `region` grown by [`LayerPaint::sampling_insets`]: every texel whose change can alter the
    /// layer's output.
    pub(super) footprint: ResolvedRect,
    /// Whether any pass samples the parent capture, so the dependency reaches outside `region`.
    pub(super) backdrop: bool,
    /// Whether the layer sits inside another layer, so the texture it samples is an intermediate
    /// this frame has to paint rather than last frame's target.
    pub(super) nested: bool,
}

/// Every layer in `chunk` whose output reads texels beyond the fragment it writes.
///
/// Two questions, one answer. A pass that samples the parent capture makes the layer depend on
/// backdrop outside its own box — a frost kernel taps past the silhouette, a lens compresses the
/// surroundings into its rim band. A pass that samples its own content at a distance depends on
/// neighbouring *content* texels instead. Both are declared by `Pass::reach`, so both are folded
/// into `sampling_insets`, and both want the same thing from damage: the layer's box inside the
/// clip. The difference is only what the clip has to contain.
///
/// Layers that sample nothing at a distance are absent: a plain fill, a glyph run, an untransformed
/// composite. They are correct under any clip that covers the pixels they write.
pub(super) fn dependencies(chunk: &riode::scene::SceneChunk) -> Vec<Dependency> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    for command in chunk.commands.iter() {
        match command {
            SceneCommand::BeginLayer {
                extent, paint, ..
            } => {
                let insets = sampling_insets(extent, paint);
                let backdrop = paint.reads_backdrop();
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

/// The paint box of a layer, floor/ceil-ed out to whole logical px so a fractional box cannot
/// leave its last column out of a scissor.
fn paint_box(extent: &ResolvedRect) -> ResolvedRect {
    ResolvedRect::new(
        extent.x.floor(),
        extent.y.floor(),
        extent.width.ceil(),
        extent.height.ceil(),
    )
}

/// How far this paint reads outside each of its fragments.
fn sampling_insets(extent: &ResolvedRect, paint: &LayerPaint) -> Outsets {
    let geo = Geo::new(extent.width, extent.height, [0.0; 4], 0.0);
    paint.sampling_insets(&geo)
}

/// The damage change that can reach this layer at all.
///
/// A backdrop reader is reachable from outside its box, so it triggers on the footprint. A pass
/// that only samples its own content is reachable from inside the box: the texels it reads are its
/// own children, and those live in `region`.
fn trigger(dependency: &Dependency) -> ResolvedRect {
    if dependency.backdrop {
        dependency.footprint
    } else {
        dependency.region
    }
}

/// The region that must repaint because of this layer.
///
/// A root backdrop reader samples the frame target, which is loaded: outside the repaint region it
/// holds last frame's pixels, and those are still the right ones there, because the erase and the
/// repaint cover the same region. So only its own box has to repaint.
///
/// A nested backdrop reader samples an intermediate target, and those are cleared to transparent at
/// `BeginLayer` and then painted *under the current repaint clip*. Everything it taps outside that
/// clip would be transparent, so the clip has to cover its whole footprint instead.
///
/// A content reader always lands on `region`: its own target is cleared everywhere and painted
/// only inside its box, so texels outside the box are transparent in a full redraw too, and only
/// the inside has to be in the clip.
fn required_repaint(dependency: &Dependency) -> ResolvedRect {
    if dependency.nested && dependency.backdrop {
        dependency.footprint
    } else {
        dependency.region
    }
}

/// Widens `damage` until every layer that depends on the changed region repaints.
///
/// Iterates to a fixpoint: adding a layer's box is itself a change that can bring another chunk's
/// dependency into range.
///
/// The unit is the layer's own box, not the chunk it lives in. A chunk is a batching unit and says
/// nothing about what depends on what — widening to `chunk.bounds` repainted every element batching
/// happens to have put beside the effect, and a chunk is often the whole viewport.
pub(crate) fn expand_sampling_dependencies(scene: &Scene, damage: &mut DamageRegion) {
    loop {
        let mut grew = false;
        for chunk in &scene.chunks {
            for dependency in dependencies(chunk) {
                let reached = trigger(&dependency);
                let known = damage.rects();
                if known.iter().any(|rect| rect.contains_rect(&reached)) {
                    continue;
                }
                if !known.iter().any(|rect| rect.overlaps(&reached)) {
                    continue;
                }
                let repaint = required_repaint(&dependency);
                if known.iter().any(|rect| rect.contains_rect(&repaint)) {
                    continue;
                }
                damage.push(repaint);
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
/// Every chunk takes the same per-clip path: the damage above already covers each dependency's box,
/// so the clip set is the repaint region and the chunk is painted once per damage rect, disjoint by
/// construction.
pub(super) fn repaint_clips(
    chunk: &riode::scene::SceneChunk,
    repaint: &DamageRegion,
    clear: bool,
) -> Vec<Option<ResolvedRect>> {
    if clear {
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
