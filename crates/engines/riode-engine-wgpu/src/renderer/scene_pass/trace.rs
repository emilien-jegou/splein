// Responsibility: Emits opt-in per-operation raster diagnostics for scene passes.

use super::imports::*;

use super::pass_state::scissor_rect;

pub(super) struct RasterTrace<'a> {
    pub sw: u32,
    pub sh: u32,
    pub active_layer: Option<usize>,
    pub next_layer: usize,
    pub applied_scissor: Option<(u32, u32, u32, u32)>,
    pub rect_vertices: &'a [RectVertex],
    pub glyph_vertices: &'a [GlyphVertex],
}

impl RasterTrace<'_> {
    fn target(&self) -> String {
        self.active_layer
            .map_or_else(|| "persistent".to_string(), |slot| format!("layer:{slot}"))
    }
}

fn glyph_bounds(start: u32, count: u32, vertices: &[GlyphVertex]) -> Option<ResolvedRect> {
    let end = start.checked_add(count)? as usize;
    let vertices = vertices.get(start as usize..end)?;
    let (x0, y0, x1, y1) = vertices.iter().fold(
        (
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ),
        |(x0, y0, x1, y1), vertex| {
            (
                x0.min(vertex.pos[0]),
                y0.min(vertex.pos[1]),
                x1.max(vertex.pos[0]),
                y1.max(vertex.pos[1]),
            )
        },
    );
    Some(ResolvedRect::new(x0, y0, x1 - x0, y1 - y0))
}

fn rect_vertex_positions(start: u32, count: u32, vertices: &[RectVertex]) -> Vec<[f32; 2]> {
    let start = start as usize;
    let end = start.saturating_add(count as usize);
    vertices
        .get(start..end)
        .unwrap_or_default()
        .iter()
        .map(|vertex| vertex.pos)
        .collect()
}

fn scissor_details(scissor: &Option<ResolvedRect>, sw: u32, sh: u32) -> String {
    let requested = scissor.map(|rect| (rect.x, rect.y, rect.width, rect.height));
    let pixels = scissor_rect(scissor, LayerTarget::surface(sw, sh));
    format!("requested={requested:?} viewport=({sw}, {sh}) pixels={pixels:?}")
}

fn trace_after_children(
    index: usize,
    region: &ResolvedRect,
    scissor: &Option<ResolvedRect>,
    trace: &RasterTrace<'_>,
) {
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    riode_core::runtime::frame_trace::event(
        "raster.op",
        format_args!(
            "index={index} kind=after_children target={target} target_size={target_size} region={region:?} scissor={scissor:?} {} applied_scissor={:?}",
            scissor_details(scissor, trace.sw, trace.sh),
            trace.applied_scissor,
        ),
    );
}

fn trace_base_quads(index: usize, start: u32, count: u32) {
    riode_core::runtime::frame_trace::event(
        "raster.op",
        format_args!("index={index} kind=base start={start} count={count}"),
    );
}

pub(super) fn trace_op(index: usize, op: &Op, trace: RasterTrace<'_>) {
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    match op {
        Op::BaseQuads { start, count } => trace_base_quads(index, *start, *count),
        Op::Path {
            start,
            count,
            scissor,
        } => trace_vertex_range(
            index,
            "path",
            (*start, *count),
            &DrawTrace {
                scissor,
                bind: 0,
                trace: &trace,
            },
        ),
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => trace_vertex_range(
            index,
            "image",
            (*start, *count),
            &DrawTrace {
                scissor,
                bind: *bind,
                trace: &trace,
            },
        ),
        Op::SurfaceDirect {
            region,
            content,
            paint,
            scissor,
            ..
        } => trace_stamped(
            index,
            "surface",
            (*region, *content),
            scissor,
            &trace,
            paint.shape.is_some(),
            paint.surface.is_some(),
        ),
        Op::Chain {
            region, scissor, ..
        } => trace_after_children(index, region, scissor, &trace),
        Op::Glyphs {
            start,
            count,
            scissor,
            ..
        } => {
            let bounds = glyph_bounds(*start, *count, trace.glyph_vertices);
            riode_core::runtime::frame_trace::event(
                "raster.op",
                format_args!(
                    "index={index} kind=glyphs target={target} target_size={target_size} start={start} count={count} bounds={bounds:?} scissor={scissor:?} {} applied_scissor={:?}",
                    scissor_details(scissor, trace.sw, trace.sh),
                    trace.applied_scissor,
                ),
            );
        }
        Op::BeginLayer {
            region,
            content,
            paint,
            ..
        } => trace_begin_layer(index, *region, *content, paint, &trace),
        Op::EndLayer {
            start,
            count,
            scissor,
            region,
            content,
            paint,
        } => {
            let viewport = ResolvedRect::new(0.0, 0.0, trace.sw as f32, trace.sh as f32);
            let output = crate::layer_geometry::composite_output_bounds(paint, region, &viewport);
            riode_core::runtime::frame_trace::event(
                "raster.op",
                format_args!(
                    "index={index} kind=end-layer source_target={target} source_size={target_size} start={start} count={count} vertices={:?} region={region:?} content={content:?} output={output:?} viewport={} scissor={scissor:?} {} applied_scissor={:?} composite={} surface={}",
                    rect_vertex_positions(*start, *count, trace.rect_vertices),
                    target_size,
                    scissor_details(scissor, trace.sw, trace.sh),
                    trace.applied_scissor,
                    paint
                        .composite
                        .as_ref()
                        .is_some_and(|effect| !effect.is_empty()),
                    paint.surface.is_some(),
                ),
            );
        }
    }
}


/// A vertex-range draw's trace inputs: what the shared line interpolates.
struct DrawTrace<'a> {
    scissor: &'a Option<ResolvedRect>,
    bind: u32,
    trace: &'a RasterTrace<'a>,
}

/// The shared shape of a vertex-range draw's trace line: kind, range, bind
/// when the draw carries a texture, and the scissor pair.
fn trace_vertex_range(index: usize, kind: &str, range: (u32, u32), draw: &DrawTrace) {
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
fn trace_stamped(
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
fn trace_begin_layer(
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
