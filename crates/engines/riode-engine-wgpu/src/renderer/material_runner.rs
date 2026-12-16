// Responsibility: Dispatches material, overlay, and post-effect passes using pre-cached persistent bind groups.

mod imports {
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::renderer::encode_census;
    pub(super) use crate::material_pipeline::{
        CaptureGroupSpec, EffectGroupSpec, EffectPipelineSpec, MaterialPipelineCache,
        MaterialPipelineSpec,
    };
    pub(super) use crate::compose::{
        Fusion, GroupPhase, Lane, GEO_SLOT_BYTES, SURFACE_VERTICES,
    };
    pub(super) use crate::renderer::buffers::{StagingBuffers, UniformSlot};
    pub(super) use crate::renderer::layers::LayerTarget;
    pub(super) use crate::texel::{self, Rounding};
    pub(super) use super::{CaptureRect, MaterialRunner};
    pub(super) use crate::command::{Op, Placement};
    pub(super) use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
}

use self::imports::*;

#[path = "material_runner/effect.rs"]
mod effect;

#[path = "material_runner/target.rs"]
mod target;

#[path = "material_runner/surface.rs"]
mod surface;

/// The parent capture a surface or overlay group samples: the layer's backdrop pyramid.
///
/// The view spans the whole level chain, so a pass can ask the sampler for any `blur_lod`.
/// `origin`/`extent` are the capture's device-space rect: a capture is a region, and
/// `capture_uv` cannot turn an absolute position into a texel of it without them.
#[derive(Clone, Copy)]
pub(crate) struct Capture<'a> {
    pub view: &'a wgpu::TextureView,
    pub rect: CaptureRect,
}

/// A capture as the shader's uniform states it: its device-space rect, and the grid its texels
/// were materialised on.
///
/// The two are independent: the rect turns an absolute position into a uv, the ratio turns a
/// pass's device-px radius into a level of the chain the capture carries. A capture is a copy of
/// its parent target, so the ratio is that target's resolution.
#[derive(Clone, Copy)]
pub(crate) struct CaptureRect {
    pub origin: Point,
    pub extent: (u32, u32),
    pub ratio: f32,
}

/// Draw inputs shared by the surface and overlay phases.
///
/// The two differ only in which chain runs and when, so one draw covers both: a node's
/// surface (over `region`, resolved against `content`) and its after-children overlay.
pub(crate) struct SurfaceDraw<'a> {
    pub region: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub stage_geo: Option<riode_core::foundation::Geo>,
    pub content_region: Option<&'a ResolvedRect>,
    pub capture: Option<Capture<'a>>,
    pub phase: GroupPhase,
    /// The other boxes one draw stamps, when the planner grouped them: empty for the ordinary
    /// single-element draw. [`Op::placements`] is the one reader that knows both shapes.
    pub rest: &'a [Placement],
    /// Which fusion group of the phase this is, and where the one before it landed.
    pub group: usize,
    pub accumulated: Option<&'a wgpu::TextureView>,
    /// Write the colour as-is: every group but the phase's last.
    pub replace: bool,
    /// Where this node's mask is cut. `Content` only for a layer's own bundle, whose mask has to cut
    /// everything the layer produced — its own surface included is a double cut, so the surface is
    /// left alone and the composite does the cutting.
    pub mask_cut: riode_core::scene::command::MaskCut,
}

pub(crate) struct MaterialRunner<'a> {
    pub gpu: &'a WgpuContext,
    pub buffers: &'a StagingBuffers,
    pub effect_sampler: &'a wgpu::Sampler,
    pub scale: f32,
    /// The surface's own factor: what a `px` in a pass's payload resolves against.
    pub density: f32,
    pub sw: u32,
    pub sh: u32,
    /// The fusion partition this renderer's arm asks for: the runner draws one pass per group
    /// under `OnePerPass`, and asks the composer for the same partition it draws.
    pub fusion: Fusion,
    /// Device-space origin of the active render target.
    pub origin: Point,
}

impl<'a> MaterialRunner<'a> {}
