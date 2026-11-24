use crate::command::Op;

use super::pass_state::scissor_rect;

pub(super) fn trace_op(index: usize, op: &Op, sw: u32, sh: u32) {
    match op {
        Op::BaseQuads { start, count } => {
            riode::runtime::frame_trace::event(
                "raster.op",
                format_args!("index={index} kind=base start={start} count={count}"),
            );
        }
        Op::Images {
            start,
            count,
            scissor,
            bind,
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=image start={start} count={count} bind={bind} scissor={scissor:?} pixels={:?}",
                                scissor_rect(scissor, sw, sh),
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
                                "index={index} kind=surface region={region:?} underlay={underlay_region:?} scissor={scissor:?} pixels={:?} shape={} surface={}",
                                scissor_rect(scissor, sw, sh),
                                paint.shape.is_some(),
                                paint.surface.is_some(),
                            ),
                        );
        }
        Op::Glyphs {
            start,
            count,
            scissor,
            ..
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=glyphs start={start} count={count} scissor={scissor:?} pixels={:?}",
                                scissor_rect(scissor, sw, sh),
                            ),
                        );
        }
        Op::BeginLayer {
            region,
            surface_region,
            paint,
        } => {
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=begin-layer region={region:?} content={surface_region:?} underlay={} surface={}",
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
            riode::runtime::frame_trace::event(
                            "raster.op",
                            format_args!(
                                "index={index} kind=end-layer start={start} count={count} region={region:?} content={surface_region:?} scissor={scissor:?} pixels={:?} surface={}",
                                scissor_rect(scissor, sw, sh),
                                paint.surface.is_some(),
                            ),
                        );
        }
    }
}
