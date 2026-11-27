// Responsibility: Dispatches material, overlay, and post-effect passes using pre-cached persistent bind groups.

mod imports {
    pub(super) use crate::context::WgpuContext;
    pub(super) use crate::material_pipeline::{
        EffectPipelineEntry, EffectPipelineSpec, MaterialPipelineCache, MaterialPipelineSpec,
    };
    pub(super) use riode_primitives::GroupPhase;
    pub(super) use crate::renderer::buffers::StagingBuffers;
    pub(super) use crate::renderer::layers::LayerTarget;
    pub(super) use riode::foundation::{LayerPaint, Point, ResolvedRect};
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
    pub origin: Point,
    pub extent: (u32, u32),
}

/// Draw inputs for the underlay phase.
pub(crate) struct UnderlayDraw<'a> {
    pub draw: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub capture: Option<Capture<'a>>,
}

/// Draw inputs for one paint bundle: coverage quad plus content geometry.
pub(crate) struct PaintDraw<'a> {
    /// The box the stamp must cover.
    pub region: &'a ResolvedRect,
    /// The node's own box: the shape geometry resolves against it.
    pub content: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    /// The capture this node's chains may sample.
    pub capture: Option<Capture<'a>>,
}

/// Draw inputs shared by the surface and overlay phases.
///
/// The two differ only in which chain runs and when, so one draw covers both: a node's
/// surface (over `region`, resolved against `content`) and its after-children overlay.
pub(crate) struct SurfaceDraw<'a> {
    pub region: &'a ResolvedRect,
    pub paint: &'a LayerPaint,
    pub stage_geo: Option<riode::foundation::Geo>,
    pub content_region: Option<&'a ResolvedRect>,
    pub capture: Option<Capture<'a>>,
    pub phase: GroupPhase,
}

pub(crate) struct MaterialRunner<'a> {
    pub gpu: &'a WgpuContext,
    pub buffers: &'a StagingBuffers,
    pub effect_sampler: &'a wgpu::Sampler,
    pub scale: f32,
    pub sw: u32,
    pub sh: u32,
    /// Device-space origin of the active render target.
    pub origin: Point,
}

impl<'a> MaterialRunner<'a> {
    /// Draws the underlay phase before a node's own surface.
    pub(crate) fn draw_underlay(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        input: UnderlayDraw<'_>,
    ) {
        let UnderlayDraw {
            draw: draw_region,
            content: content_region,
            paint,
            capture,
        } = input;
        let Some(underlay) = paint.underlay.as_ref() else {
            return;
        };
        let underlay_paint = LayerPaint {
            shape: paint.shape.clone(),
            surface: Some(underlay.clone()),
            ..LayerPaint::default()
        };
        let dpr = self.scale.max(f32::EPSILON);
        let stage_geo = paint.resolve_shape_geo(riode::foundation::Geo::new(
            content_region.width / dpr,
            content_region.height / dpr,
            [0.0; 4],
            0.0,
        ));
        self.draw_surface(
            materials,
            pass,
            SurfaceDraw {
                region: draw_region,
                paint: &underlay_paint,
                stage_geo: Some(stage_geo),
                content_region: Some(content_region),
                capture,
                phase: GroupPhase::Surface,
            },
        );
    }

    /// Draws one paint bundle: the underlay and the surface, both stamped
    /// over `region` (the coverage box) and resolved against `content` (the
    /// node's own box). The two differ only by the paint outsets.
    pub(crate) fn draw_bundle(
        &self,
        materials: &mut MaterialPipelineCache,
        pass: &mut wgpu::RenderPass<'_>,
        draw: PaintDraw<'_>,
    ) {
        let PaintDraw {
            region,
            content,
            paint,
            capture,
        } = draw;
        self.draw_underlay(
            materials,
            pass,
            UnderlayDraw {
                draw: region,
                content,
                paint,
                capture,
            },
        );
        self.draw_surface(
            materials,
            pass,
            SurfaceDraw {
                region,
                paint,
                stage_geo: None,
                content_region: Some(content),
                capture,
                phase: GroupPhase::Surface,
            },
        );
    }

}
