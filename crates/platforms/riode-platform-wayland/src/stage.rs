// Responsibility: Composes one paint into the stages the compositor draws.

//! The wire's sending half.
//!
//! A stage on the wire is a complete WGSL module plus the data that module reads. Both already exist
//! on this side — they *are* the engine's composition output — so nothing here re-derives a look: it
//! asks the composer for the module the engine would draw with, and forwards it with the lanes the
//! engine would stage.
//!
//! # What is composed, and why only that
//!
//! The **composite** phase. A node's surface phase is the node's own paint — its fill, its rim, its
//! shape — and on a compositor that is the client's surface content, which the compositor already
//! has. What it cannot know is the effect *over the backdrop*: the frosted panel, the lens, the tint
//! pulled through the parent's pixels. That is the composite chain, and it is what rides the wire.
//!
//! Two conventions come with that, and both are the plugin's binding contract:
//!
//! - `content` (group 1, binding 0) is the *previous stage's output* — transparent for the first
//!   stage. A module that starts from the node's own content therefore starts from nothing here,
//!   which is right: its content is the client's surface, not ours.
//! - `backdrop` (group 1, binding 1) is the parent snapshot, which the plugin blurs at
//!   [`ComposedStage::backdrop_sigma`] when the paint asks for one.
//!
//! One paint composes to one stage per fusion group: the composer splits a chain where a pass needs
//! something the open draw cannot give it, and each group is a draw. Their order is the stack.

use riode_core::foundation::{Geo, LayerPaint, ResolvedRect};
use riode_engine_wgpu::compose::{
    compose_group, group_count, write_group_uniforms, ElementGeoFrame, Fusion, GroupPhase,
    ELEMENT_GEO_LANES,
};

use crate::item_hints::BackdropNeed;

/// One composed stage, ready for [`crate::upload_stage`].
///
/// Owned rather than borrowing from the paint: a stage outlives the frame that composed it, and a
/// caller should not have to keep the paint alive to send it.
#[derive(Clone, Debug)]
pub struct ComposedStage {
    /// The engine's composed module for this group, verbatim.
    pub wgsl: String,
    /// That module's uniform block, little-endian f32.
    pub uniforms: Vec<u8>,
    /// The `ElementGeo` lanes, in the order the struct declares them.
    pub geo: [f32; ELEMENT_GEO_LANES],
    /// The parent snapshot's device-space region. The snapshot is the surface, so this starts at the
    /// surface origin; the module's absolute reads are relative to it.
    pub capture: [f64; 4],
    /// Texels per device pixel in that snapshot: the compositor holds it at device resolution.
    pub capture_ratio: f64,
    /// Which snapshot the module reads.
    pub backdrop: BackdropNeed,
    /// The `read_blurred` sigma in device px — the widest any pass in the stage asks for, because
    /// one snapshot serves the whole stack and a narrower one would under-blur the pass that asked
    /// for more.
    pub backdrop_sigma: f64,
}

/// The stages `paint` composes to for a surface of `device` px, in stack order.
///
/// Empty when the paint declares no composite chain: there is no effect to draw over the backdrop,
/// so the compositor keeps its own fallback. That is the honest answer, not a failure.
#[must_use]
pub(crate) fn stages_for(paint: &LayerPaint, device: (f32, f32), scale: f32) -> Vec<ComposedStage> {
    let (width, height) = device;
    let Some(chain) = paint.composite.as_ref() else {
        return Vec::new();
    };
    if !(width > 0.0 && height > 0.0) {
        return Vec::new();
    }
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    // The element box the module's geometry resolves against. On a compositor the node *is* the
    // surface: one effect, one box. The silhouette comes from the shape hint, not from the module,
    // because a paint's shape passes live in the surface phase.
    let geo = paint.resolve_shape_geo(Geo::new([width / scale, height / scale], [0.0; 4], 0.0));
    let sigma = chain.backdrop_sigma(&geo) * scale;
    let backdrop = match paint.reads_backdrop() {
        false => BackdropNeed::None,
        true if sigma > 0.0 => BackdropNeed::Blurred,
        true => BackdropNeed::Sharp,
    };
    let region = [0.0, 0.0, width, height];
    // One effect, one box: on a compositor the node *is* the surface, so the quad a draw covers
    // and the box its shape resolves against are the same rect.
    let whole = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(width)
        .height(height)
        .build();
    let geo_lanes = ElementGeoFrame::for_paint()
        .quad(whole)
        .node(whole)
        .surface([width, height])
        .scale(scale)
        .origin([0.0, 0.0])
        .capture(region)
        .capture_ratio(1.0)
        .boundary(paint.boundary.id())
        .call()
        .lanes();

    (0..group_count(paint, GroupPhase::Composite, Fusion::Fused))
        .map(|group| {
            let composed = compose_group()
                .paint(paint)
                .phase(GroupPhase::Composite)
                .group(group)
                .fusion(Fusion::Fused)
                .call();
            let mut lanes = vec![0.0f32; composed.total_uniform_size.max(16) / 4];
            write_group_uniforms()
                .paint(paint)
                .phase(GroupPhase::Composite)
                .group(group)
                .geo(&geo)
                .lanes(&mut lanes)
                .fusion(Fusion::Fused)
                .call();
            let uniforms: Vec<u8> = lanes.iter().flat_map(|lane| lane.to_ne_bytes()).collect();
            ComposedStage {
                wgsl: composed.wgsl,
                uniforms,
                geo: geo_lanes,
                capture: [
                    f64::from(region[0]),
                    f64::from(region[1]),
                    f64::from(region[2]),
                    f64::from(region[3]),
                ],
                capture_ratio: 1.0,
                backdrop,
                backdrop_sigma: f64::from(sigma.max(0.0)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::foundation::Chain;
    use riode_primitives::Fill;

    fn filled() -> LayerPaint {
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(Fill::solid(0xFF0000))])),
            ..LayerPaint::default()
        }
    }

    /// A composite chain composes to one stage per fusion group, and the module is a real entry
    /// point rather than an empty string.
    #[test]
    fn a_composite_chain_composes_to_a_drawable_module() {
        let stages = stages_for(&filled(), (320.0, 200.0), 1.0);
        assert_eq!(stages.len(), 1, "one fused group is one stage");
        let stage = &stages[0];
        assert!(
            stage.wgsl.contains("@fragment"),
            "the module declares an entry"
        );
        assert!(
            stage.wgsl.contains("fn fs_main"),
            "and it is the composite entry"
        );
        assert!(
            stage.uniforms.len() >= 16 && stage.uniforms.len().is_multiple_of(16),
            "uniforms are whole vec4s, got {}",
            stage.uniforms.len()
        );
    }

    /// The lanes are stated in the surface's own device space, which is what the plugin binds.
    #[test]
    fn the_lanes_describe_the_surface() {
        let stages = stages_for(&filled(), (320.0, 200.0), 2.0);
        let lanes = stages[0].geo;
        assert_eq!(
            &lanes[0..4],
            &[0.0, 0.0, 320.0, 200.0],
            "region is the surface"
        );
        assert_eq!(&lanes[4..6], &[320.0, 200.0], "surface extent is device px");
        assert_eq!(lanes[6], 2.0, "dpr is the display scale");
        assert_eq!(
            &lanes[14..18],
            &[0.0, 0.0, 320.0, 200.0],
            "capture is the surface"
        );
        assert_eq!(lanes[18], 1.0, "the snapshot is on the device grid");
    }

    /// No composite chain means no effect to draw: empty, and the compositor keeps its fallback.
    #[test]
    fn a_paint_without_a_composite_chain_composes_nothing() {
        assert!(stages_for(&LayerPaint::default(), (320.0, 200.0), 1.0).is_empty());
    }

    /// A degenerate surface composes nothing rather than dividing by zero downstream.
    #[test]
    fn a_zero_sized_surface_composes_nothing() {
        assert!(stages_for(&filled(), (0.0, 200.0), 1.0).is_empty());
    }

    /// A fill reads no capture, so nothing needs a snapshot.
    #[test]
    fn a_paint_that_reads_no_capture_asks_for_no_snapshot() {
        let stages = stages_for(&filled(), (320.0, 200.0), 1.0);
        assert_eq!(stages[0].backdrop, BackdropNeed::None);
        assert_eq!(stages[0].backdrop_sigma, 0.0);
    }
}
