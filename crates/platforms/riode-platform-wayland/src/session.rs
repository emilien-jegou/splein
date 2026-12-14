// Responsibility: Owns one presented surface — its layer, its engine, its swapchain and its frame pace.
//
// A session is what used to be the whole host: the layer surface, the logical size from its last
// configure, the scale its output asked for, the glass hints that belong to it, and the engine that
// lays it out. What it does *not* own is anything shared — the connection, the protocol states, the
// hot-reload supervisor and the map of sessions all stay with [`OverlayHost`], because a bar on two
// monitors is two surfaces and one app.
//
// Layout state cannot be shared between sessions, and that is why each one holds its own engine: a
// surface is laid out for its own viewport, and two monitors with two sizes cannot share one. The
// reactive runtime goes with the engine, so each screen's hooks are its own — the alternative, one
// runtime driving N engines, would make one screen's state a function of when the other drew.

use std::time::Instant;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::shell::wlr_layer::LayerSurface;
use smithay_client_toolkit::shell::WaylandSurface;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_output;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use riode_shared::app::extension::AppExtension;
use riode_shared::app::runner::frame_flow;
use riode_shared::foundation::{LayerPaint, Point, ResolvedRect};
use riode_shared::input::{PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase};
use riode_shared::runtime::Engine;

use crate::background_effect::upload_blur_region;
use crate::host::OverlayHost;
use crate::item_hints::{upload_item_shape, upload_stage, RiodeItemV1, Stage};
use crate::stage::stages_for;
use crate::WaylandBackend;

/// Longest step the engine may take in one tick, so a stalled surface does not fast-forward motion.
const MAX_STEP: f32 = 0.1;

/// What a surface's input region covers.
///
/// Two states, not a `bool`: the whole point of the flag is that a click-through overlay must be
/// told apart from one that takes the pointer at a call site far from its declaration.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum InputRegion {
    /// The whole surface takes the pointer.
    Full,
    /// Nothing does: clicks fall through to whatever is under the overlay.
    Empty,
}

/// One surface the host presents into, with everything that belongs to it alone.
pub(crate) struct SurfaceSession {
    /// The layer-shell surface. Its `wl_surface` id is this session's key in the host's map.
    pub(crate) layer: LayerSurface,
    /// The output this surface covers, when it is bound to one. `None` is an unbound layer surface,
    /// which the compositor places wherever it likes.
    pub(crate) output: Option<wl_output::WlOutput>,
    /// Logical size from the last configure; the backend keeps the physical one.
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Device px per logical px, as the output reports it. Also sent as the surface's buffer scale,
    /// which is what makes a 2× monitor show a screen-sized overlay instead of its top-left quarter.
    pub(crate) scale: i32,
    pub(crate) configured: bool,
    /// Set between `frame()` request and its callback: a commit while a buffer is pending would
    /// present twice for one refresh, so painting waits instead.
    pub(crate) waiting_for_frame: bool,
    /// Physical size waiting for the next present (`None` = unchanged).
    pub(crate) pending_resize: Option<(u32, u32)>,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) pointer_down: bool,
    /// The scene, its reactive runtime, and the swapchain this surface presents through.
    pub(crate) engine: Engine,
    pub(crate) backend: WaylandBackend,
    /// One effect + one item object: the protocols allow at most one of each per surface.
    pub(crate) effect: Option<ExtBackgroundEffectSurfaceV1>,
    pub(crate) item: Option<RiodeItemV1>,
    /// Whether this session's engine already has the hot-reload factory installed. Per session,
    /// because a surface opened after the first reload still has to be told about it.
    pub(crate) root_installed: bool,
}

impl SurfaceSession {
    /// The key the host's map uses, and the one every protocol event routes by.
    pub(crate) fn key(&self) -> ObjectId {
        self.layer.wl_surface().id()
    }

    /// Presents one frame and asks the compositor for the callback that will schedule the next.
    ///
    /// One callback at a time: a pointer or configure present while one is outstanding renders (the
    /// scene changed) but does not queue a second, so a burst collapses into one repaint per refresh
    /// instead of a runaway callback chain.
    pub(crate) fn present(&mut self, qh: &QueueHandle<OverlayHost>) {
        if !self.configured {
            return;
        }
        if !self.waiting_for_frame {
            let wl_surface = self.layer.wl_surface().clone();
            wl_surface.frame(qh, wl_surface.clone());
            self.waiting_for_frame = true;
        }
        let resize = self.pending_resize.take();
        let mut no_extensions: [Box<dyn AppExtension>; 0] = [];
        frame_flow::present_one(
            &mut self.engine,
            &mut self.backend,
            &mut no_extensions,
            resize,
            self.scale as f64,
        );
    }

    /// Ticks the engine by the wall time since this surface's last tick.
    pub(crate) fn advance(&mut self) {
        let now = Instant::now();
        let dt = self
            .last_frame
            .replace(now)
            .map_or(0.0, |prev| now.duration_since(prev).as_secs_f32().min(MAX_STEP));
        self.engine.advance(dt);
    }

    /// Takes the layer's configure: new logical size, and a physical resize for the next present.
    pub(crate) fn configure(&mut self, (width, height): (u32, u32)) {
        // A bottom-anchored layer keeps its boot size when the compositor sends zero.
        let width = if width == 0 { self.width } else { width };
        let height = if height == 0 { self.height } else { height };
        self.width = width.max(1);
        self.height = height.max(1);
        self.configured = true;
        self.pending_resize = Some(self.device_extent());
    }

    /// Adopts a scale the output reported, returning whether it moved.
    ///
    /// The scale is both a coordinate conversion (the swapchain is device pixels) and a statement on
    /// the surface: a buffer that is 2× its logical size has to say so, or the compositor scales it
    /// up a second time and only the top-left corner of the frame lands on screen.
    pub(crate) fn adopt_scale(&mut self, scale: i32) -> bool {
        if scale <= 0 || scale == self.scale {
            return false;
        }
        self.scale = scale;
        self.layer.wl_surface().set_buffer_scale(scale);
        self.pending_resize = Some(self.device_extent());
        true
    }

    /// The surface's size in device px.
    pub(crate) fn device_extent(&self) -> (u32, u32) {
        let scale = u32::try_from(self.scale).unwrap_or(1).max(1);
        (
            self.width.saturating_mul(scale),
            self.height.saturating_mul(scale),
        )
    }

    /// Hands one pointer event to this surface's engine, at a position local to it.
    ///
    /// The host has already decided the surface takes the pointer at all: a click-through overlay
    /// never reaches here, because its input region is empty and the compositor sends it nothing.
    pub(crate) fn pointer(&mut self, at: Point, phase: PointerPhase, qh: &QueueHandle<OverlayHost>) {
        self.engine.queue_pointer_event(PointerEvent {
            position: at,
            button: PointerButton::Primary,
            phase,
            // The overlay is a mouse surface: one contact, and the platform reports no others.
            id: PointerId::PRIMARY,
            click_count: 0,
            kind: PointerKind::Mouse,
            force: None,
            shift: false,
            alt: false,
            ctrl: false,
            meta: false,
        });
        self.advance();
        self.present(qh);
    }

    /// The pointer region this surface declares: the whole surface, or nothing at all.
    pub(crate) fn sync_input_region(
        &mut self,
        compositor: &CompositorState,
        qh: &QueueHandle<OverlayHost>,
        region: InputRegion,
    ) {
        let wl_region = compositor.wl_compositor().create_region(qh, ());
        if region == InputRegion::Full {
            let (width, height) = (
                i32::try_from(self.width).unwrap_or(i32::MAX),
                i32::try_from(self.height).unwrap_or(i32::MAX),
            );
            wl_region.add(0, 0, width, height);
        }
        self.layer.wl_surface().set_input_region(Some(&wl_region));
        wl_region.destroy();
    }

    /// Surface-extent hints: the layer *is* the effect area, so the blur region and the shape are the
    /// surface rectangle, and the stage stack is the app's backdrop paint composed by the engine.
    ///
    /// All of them describe one surface and are sent together so they cannot disagree. Restating the
    /// whole stack is how a shrinking one cannot leak — the plugin latches by index.
    pub(crate) fn upload_hints(
        &mut self,
        compositor: &CompositorState,
        qh: &QueueHandle<OverlayHost>,
        backdrop: Option<&LayerPaint>,
    ) {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        if let Some(effect) = self.effect.as_ref() {
            upload_blur_region(
                qh,
                compositor.wl_compositor(),
                effect,
                &[ResolvedRect::new(0.0, 0.0, w as f32, h as f32)],
            );
        }
        let Some(item) = self.item.as_ref() else {
            return;
        };
        // The shape is the surface, which is what the hint has to agree with after a resize.
        upload_item_shape(item, [0.0, 0.0, f64::from(w), f64::from(h)], [0.0; 4]);
        let scale = self.scale.max(1) as f32;
        let device = (w as f32 * scale, h as f32 * scale);
        let stages = backdrop.map_or_else(Vec::new, |paint| stages_for(paint, device, scale));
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
