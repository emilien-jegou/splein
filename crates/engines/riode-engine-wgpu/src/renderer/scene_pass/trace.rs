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
    riode::runtime::frame_trace::event(
        "raster.op",
        format_args!(
            "index={index} kind=after_children target={target} target_size={target_size} region={region:?} scissor={scissor:?} {} applied_scissor={:?}",
            scissor_details(scissor, trace.sw, trace.sh),
            trace.applied_scissor,
        ),
    );
}

fn trace_base_quads(index: usize, start: u32, count: u32) {
    riode::runtime::frame_trace::event(
        "raster.op",
        format_args!("index={index} kind=base start={start} count={count}"),
    );
}

pub(super) fn trace_op(index: usize, op: &Op, trace: RasterTrace<'_>) {
    let target = trace.target();
    let target_size = format!("{}x{}", trace.sw, trace.sh);
    match op {
        Op::BaseQuads { start, count } => trace_base_quads(index, *start, *count),
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                    "index={index} kind=image target={target} target_size={target_size} start={start} count={count} bind={bind} scissor={scissor:?} {} applied_scissor={:?}",
                                scissor_details(scissor, trace.sw, trace.sh),
                                trace.applied_scissor,
                            ),
                        );
        }
        Op::SurfaceDirect {
            region,
            underlay_region,
            paint,
            scissor,
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=surface target={target} target_size={target_size} region={region:?} underlay={underlay_region:?} scissor={scissor:?} {} applied_scissor={:?} shape={} surface={}",
                                scissor_details(scissor, trace.sw, trace.sh),
                                trace.applied_scissor,
                                paint.shape.is_some(),
                                paint.surface.is_some(),
                            ),
                        );
        }
        Op::AfterChildren {
            region, scissor, ..
        } => trace_after_children(index, region, scissor, &trace),
        Op::Glyphs {
            start,
            count,
            scissor,
            ..
        } => {
            let bounds = glyph_bounds(*start, *count, trace.glyph_vertices);
            riode::runtime::frame_trace::event(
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
            surface_region,
            paint,
            ..
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=begin-layer parent_target={target} new_layer={} target_size={target_size} region={region:?} content={surface_region:?} underlay={} surface={}",
                                trace.next_layer,
                                paint.underlay.is_some(),
                                paint.surface.is_some(),
                            ),
                        );
        }
        Op::EndLayer {
            start,
            count,
            scissor,
            region,
            surface_region,
            paint,
        } => {
            let viewport = ResolvedRect::new(0.0, 0.0, trace.sw as f32, trace.sh as f32);
            let output = crate::layer_geometry::composite_output_bounds(paint, region, &viewport);
            riode::runtime::frame_trace::event(
                "raster.op",
                format_args!(
                    "index={index} kind=end-layer source_target={target} source_size={target_size} start={start} count={count} vertices={:?} region={region:?} content={surface_region:?} output={output:?} viewport={} scissor={scissor:?} {} applied_scissor={:?} composite={} surface={}",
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
