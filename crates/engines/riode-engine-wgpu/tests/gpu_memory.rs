//! Cross-checks the engine's GPU byte accounting against wgpu's own registry
//! counts. Skips (rather than fails) on machines without a usable adapter, so
//! it is safe in CI images with no GPU.

use std::sync::{Arc, Mutex, OnceLock};

use riode_core::foundation::{Chain, Color, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::GpuMeter;
use riode_engine_wgpu::WgpuContext;
use riode_engine_wgpu::WgpuRenderer;
use riode_primitives::Fill;

/// Serializes GPU-creating tests: they compete for the same driver and the
/// process-wide byte total.
fn gpu_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn context() -> Option<WgpuContext> {
    pollster::block_on(WgpuContext::init_headless(640, 480)).ok()
}

/// Live texture objects wgpu has allocated for `backend` so far.
fn wgpu_texture_allocs(instance: &wgpu::Instance) -> usize {
    // The hub report is the whole instance's now: it used to be asked per backend, which was
    // only ever a way to say "the one backend this instance has".
    instance
        .generate_report()
        .map(|global| global.hub_report().textures.num_allocated)
        .unwrap_or(0)
}

#[test]
fn renderer_report_matches_wgpu_registry_counts() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let instance = Arc::clone(gpu.instance());

    // Counting starts once the context exists: report counts allocations
    // made from here on, so renderer differences are exactly what it counts.
    let before = wgpu_texture_allocs(&instance);
    // The context's own ledger: counting starts once it exists, so everything the meter reports
    // after this point is the renderer's.
    let meter = Arc::clone(gpu.meter());
    let live_before = meter.bytes();
    // The context booked its persistent target before this baseline; the
    // renderer only reports it.
    let target_bytes = gpu.persistent_bytes();

    let renderer = WgpuRenderer::new(gpu);
    let after = wgpu_texture_allocs(&instance);

    // The engine counts the persistent target, the atlas, and the scratch
    // texture; the driver must have seen them too.
    assert!(
        renderer.gpu_memory_report().texture_objects >= (after - before),
        "engine counted {} textures, wgpu saw {} created",
        renderer.gpu_memory_report().texture_objects,
        after - before
    );

    // What this renderer booked must be exactly what the process total grew
    // by: no allocation counted twice, none left unbooked.
    let report = renderer.gpu_memory_report();
    assert_eq!(
        meter.bytes() - live_before,
        report.allocated_bytes - target_bytes,
        "renderer books every byte it allocates"
    );

    // Dropping the renderer must release every byte it booked; the context's
    // target goes with it because the renderer owns the context.
    drop(renderer);
    assert_eq!(
        meter.bytes(),
        0,
        "dropping the renderer releases its bookings and the context's targets"
    );
}

#[test]
fn context_books_its_persistent_target() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let meter: Arc<GpuMeter> = Arc::clone(gpu.meter());
    let booked = meter.bytes();
    // The persistent target is the linear intermediate, not the swapchain's format: a
    // surface format describes the window, and the frame is composited in halves per pixel.
    let expected = riode_engine_wgpu::texture_bytes(
        gpu.config().width,
        gpu.config().height,
        riode_engine_wgpu::intermediate_format(),
    );
    // Plus the 1x1 transparent capture a backdrop-declaring group binds where no capture exists.
    let dummy = riode_engine_wgpu::texture_bytes(1, 1, riode_engine_wgpu::intermediate_format());
    assert_eq!(
        booked,
        expected + dummy,
        "context books its persistent target and its capture dummy"
    );
    drop(gpu);
    assert_eq!(
        meter.bytes(),
        0,
        "a dropped context releases what it booked"
    );
}

/// A pass that reads the backdrop at a radius, so the layer owning it allocates a capture chain.
struct Blur(f32);

impl Pass for Blur {
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {\n\
         \x20   let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv((*payload).pos), 0.0);\n\
         \x20   (*payload).color = px;\n}\n"
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        self.0
    }
}

fn card(scene: &mut Scene, paint: LayerPaint) {
    let rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(640.0)
        .height(480.0)
        .build();
    let mut chunk = scene.new_chunk(rect, Point::ZERO);
    chunk.push(solid(rect, 0xFFFFFF));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::builder()
            .x(40.0)
            .y(40.0)
            .width(200.0)
            .height(120.0)
            .build(),
        extent: ResolvedRect::builder()
            .x(40.0)
            .y(40.0)
            .width(200.0)
            .height(120.0)
            .build(),
        paint,
    });
    chunk.push(solid(
        ResolvedRect::builder()
            .x(40.0)
            .y(40.0)
            .width(200.0)
            .height(120.0)
            .build(),
        0x303030,
    ));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
}

fn solid(rect: ResolvedRect, color: u32) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    }
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(640.0)
            .height(480.0)
            .build(),
    );
    damage
}

/// A capture is a chain, not a level: the ledger must book every level it allocates, or the
/// figure that decides whether sharing and aliasing are worth it is wrong by the pyramid.
#[path = "gpu_memory_tests/backdrop.rs"]
mod gpu_memory_cases;
