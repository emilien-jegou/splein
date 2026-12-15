// Responsibility: The compositor hints one surface carries — its blur region, its shape, and the stage stack behind it.

//! What the plugin needs, and what it deliberately does not.
//!
//! A stage on the wire is a complete WGSL module plus the data that module reads, and both come from
//! the *paint* — `LayerPaint`, the same value the app declared — never from an engine. That is what
//! lets this live in a host at all: composing a glass material is a function of the paint, the surface
//! size and the scale, so a host that owns no engine can still send the compositor exactly what the
//! plugin draws.
//!
//! Nothing here is a reason to fail a boot. A compositor without `ext-background-effect-v1` renders
//! the surface without glass, and one without `riode-item-v1` gets no stage stack; the app draws and
//! the picture is merely plainer.

use smithay_client_toolkit::compositor::CompositorState;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::{Dispatch, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use riode_core::foundation::{LayerPaint, ResolvedRect};

use super::px::scalar;

use super::background_effect::upload_blur_region;
use super::item_hints::{upload_item_shape, upload_stage, RiodeItemV1, Stage};
use super::stage::stages_for;

/// The hint objects one surface owns, and the paint to compose them from.
pub(crate) struct Hints {
    /// The blur region, when the compositor has the effect protocol.
    blur: Option<ExtBackgroundEffectSurfaceV1>,
    /// The item, when the riode plugin is loaded.
    item: Option<RiodeItemV1>,
    /// The paint behind the surface, when the app declared one.
    backdrop: Option<LayerPaint>,
}

impl Hints {
    /// The hints a surface carries, from whatever the compositor and the app between them have.
    pub(crate) fn new(
        blur: Option<ExtBackgroundEffectSurfaceV1>,
        item: Option<RiodeItemV1>,
        backdrop: Option<LayerPaint>,
    ) -> Self {
        Self {
            blur,
            item,
            backdrop,
        }
    }

    /// Sends every hint for a surface of `logical` px at `scale` device px per logical.
    ///
    /// Called on each configure, because all three are geometry: a blurred region the size of the
    /// surface it no longer is, or a shape hint that disagrees with the buffer, is a compositor
    /// drawing the wrong thing at the right place.
    pub(crate) fn upload<State>(
        &self,
        compositor: &CompositorState,
        qh: &QueueHandle<State>,
        logical: (u32, u32),
        scale: i32,
    ) where
        State: Dispatch<WlRegion, ()> + Dispatch<RiodeItemV1, ()> + 'static,
    {
        let (width, height) = (logical.0, logical.1);
        if width == 0 || height == 0 {
            return;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        if let Some(blur) = self.blur.as_ref() {
            upload_blur_region(
                qh,
                compositor.wl_compositor(),
                blur,
                &[ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(scalar(w))
                    .height(scalar(h))
                    .build()],
            );
        }
        let Some(item) = self.item.as_ref() else {
            return;
        };
        // The shape is the surface, which is what the hint has to agree with after a resize.
        upload_item_shape(item, [0.0, 0.0, w, h], [0.0; 4]);
        let scale = scalar(f64::from(scale.max(1)));
        let device = (scalar(w) * scale, scalar(h) * scale);
        let stages = self
            .backdrop
            .as_ref()
            .map_or_else(Vec::new, |paint| stages_for(paint, device, scale));
        item.clear_stages();
        for (index, stage) in stages.iter().enumerate() {
            upload_stage(
                item,
                &Stage {
                    stack_index: i32::try_from(index).unwrap_or(i32::MAX),
                    wgsl: &stage.wgsl,
                    uniforms: &stage.uniforms,
                    geo: &stage.geo,
                    capture: stage.capture,
                    capture_ratio: stage.capture_ratio,
                    backdrop: stage.backdrop,
                    backdrop_sigma: stage.backdrop_sigma,
                },
            );
        }
    }
}
