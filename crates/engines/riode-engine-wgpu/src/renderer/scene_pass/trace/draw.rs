// Responsibility: Formats draw and layer-boundary trace events.

use super::super::imports::*;
use super::{scissor_details, DrawTrace, RasterTrace};

/// The shared shape of a vertex-range draw's trace line: kind, range, bind
/// when the draw carries a texture, and the scissor pair.
pub(super) fn trace_vertex_range(index: usize, kind: &str, range: (u32, u32), draw: &DrawTrace) {
    let (start, count) = range;
    let trace = draw.trace;
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    riode_core::runtime::frame_trace::event(
        "raster.op",
        format_args!(
            "index={index} kind={kind} target={target} target_size={target_size} start={start} count={count} bind={} scissor={} applied_scissor={:?}",
            draw.bind,
            scissor_details(draw.scissor, trace.sw, trace.sh),
            trace.applied_scissor,
        ),
    );
}

/// The shared shape of a stamped paint draw's trace line: the region/content
/// pair, the scissor pair, and the paint's two shape facts.
#[allow(clippy::too_many_arguments)]
pub(super) fn trace_stamped(
    index: usize,
    kind: &str,
    boxes: (ResolvedRect, ResolvedRect),
    scissor: &Option<ResolvedRect>,
    trace: &RasterTrace<'_>,
    shape: bool,
    surface: bool,
) {
    let (region, content) = boxes;
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    riode_core::runtime::frame_trace::event(
        "raster.op",
        format_args!(
            "index={index} kind={kind} target={target} target_size={target_size} region={region:?} content={content:?} scissor={scissor:?} {} applied_scissor={:?} shape={shape} surface={surface}",
            scissor_details(scissor, trace.sw, trace.sh),
            trace.applied_scissor,
        ),
    );
}

/// The begin-layer trace line: the layer's two boxes and the paint's chain facts.
pub(super) fn trace_begin_layer(
    index: usize,
    region: ResolvedRect,
    content: ResolvedRect,
    paint: &LayerPaint,
    trace: &RasterTrace<'_>,
) {
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    riode_core::runtime::frame_trace::event(
        "raster.op",
        format_args!(
            "index={index} kind=begin-layer parent_target={target} new_layer={} target_size={target_size} region={region:?} content={content:?} underlay={} surface={}",
            trace.next_layer,
            paint.underlay.is_some(),
            paint.surface.is_some(),
        ),
    );
}
