// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// One backdrop-reading layer found in a chunk's op stream.
pub(super) struct BackdropReader {
    /// The layer's paint box, in logical px: the region its own output covers.
    pub(super) region: ResolvedRect,
    /// The backdrop region whose change can alter that output: `region` grown by
    /// [`LayerPaint::sampling_insets`].
    pub(super) footprint: ResolvedRect,
    /// Whether the layer is itself inside another layer, so the texture it samples is an
    /// intermediate that this frame has to paint rather than last frame's target.
    pub(super) nested: bool,
}

/// Every backdrop-reading layer in `chunk`, in paint order.
///
/// A `Chain` that samples the parent capture makes the layer depend on backdrop *outside* its
/// own box: a frost kernel taps past the silhouette and a lens compresses the surroundings into
/// its rim band. That dependency is the second question damage has to answer — not "which screen
/// region changed" but "which output depends on it" — and it is answered per layer, from the
/// passes' own declared reach.
pub(super) fn backdrop_readers(chunk: &riode::scene::SceneChunk) -> Vec<BackdropReader> {
    let mut readers = Vec::new();
    let mut depth = 0usize;
    for command in chunk.commands.iter() {
        match command {
            SceneCommand::BeginLayer {
                extent, paint, ..
            } => {
                if paint.reads_backdrop() {
                    readers.push(BackdropReader {
                        region: paint_box(extent),
                        footprint: sampling_footprint(extent, paint),
                        nested: depth > 0,
                    });
                }
                depth += 1;
            }
            SceneCommand::EndLayer { .. } => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    readers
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

/// `extent` grown by how far this paint samples the backdrop.
fn sampling_footprint(extent: &ResolvedRect, paint: &LayerPaint) -> ResolvedRect {
    let geo = Geo::new(extent.width, extent.height, [0.0; 4], 0.0);
    let insets = paint.sampling_insets(&geo);
    if insets == Outsets::ZERO {
        return paint_box(extent);
    }
    extent.outset(insets)
}

/// The region that must repaint because of this reader.
///
/// A root reader samples the frame target, which is loaded: outside the repaint region it holds
/// last frame's pixels, which are still the right ones there, because the erase and the repaint
/// cover the same region. So only its own box has to repaint.
///
/// A nested reader samples an intermediate target, and those are cleared to transparent at
/// `BeginLayer` and then painted *under the current repaint clip*. Everything the reader taps
/// outside that clip would be transparent, so the clip has to cover its whole footprint instead:
/// repainting the parent over the footprint is what populates the texels it reads.
fn required_repaint(reader: &BackdropReader) -> ResolvedRect {
    if reader.nested {
        reader.footprint
    } else {
        reader.region
    }
}

/// Widens `damage` until every effect that samples the changed region repaints.
///
/// Iterates to a fixpoint: adding a reader's box is itself a change that can bring another
/// chunk's reader into range.
///
/// The unit is the reader's own box, not the chunk it lives in. A chunk is a batching unit and
/// says nothing about what depends on what — widening to `chunk.bounds` repainted every element
/// batching happens to have put beside the effect, and a chunk is often the whole viewport.
pub(crate) fn expand_sampling_dependencies(scene: &Scene, damage: &mut DamageRegion) {
    loop {
        let mut grew = false;
        for chunk in &scene.chunks {
            for reader in backdrop_readers(chunk) {
                let known = damage.rects();
                if known.iter().any(|rect| rect.contains_rect(&reader.footprint)) {
                    continue;
                }
                if !known.iter().any(|rect| rect.overlaps(&reader.footprint)) {
                    continue;
                }
                let repaint = required_repaint(&reader);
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
/// A backdrop-reading chunk takes the same per-clip path as any other: the damage above already
/// covers each reader's box, so the clip set is the repaint region and the chunk is painted once
/// per damage rect, disjoint by construction.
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
