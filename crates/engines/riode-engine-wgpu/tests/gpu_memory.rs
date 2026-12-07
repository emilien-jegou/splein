//! Cross-checks the engine's GPU byte accounting against wgpu's own registry
//! counts. Skips (rather than fails) on machines without a usable adapter, so
//! it is safe in CI images with no GPU.

use std::sync::{Arc, Mutex, OnceLock};

use riode::foundation::{Chain, Color, Geo, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::GpuMeter;
use riode_primitives::Fill;
use riode_engine_wgpu::WgpuContext;
use riode_engine_wgpu::WgpuRenderer;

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
    let instance = Arc::clone(&gpu.instance());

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
    assert_eq!(meter.bytes(), 0, "a dropped context releases what it booked");
}

/// A pass that reads the backdrop at a radius, so the layer owning it allocates a capture chain.
struct Blur(f32);

impl Pass for Blur {
    fn own_body(&self) -> Option<&'static str> {
        Some("fn pass_apply(payload: ptr<function, FragmentPayload>) {\n\
         \x20   let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv((*payload).pos), 0.0);\n\
         \x20   (*payload).color = px;\n}\n")
    }

    fn uniform_size(&self) -> usize {
        0
    }

    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        self.0
    }
}

fn card(scene: &mut Scene, paint: LayerPaint) {
    let rect = ResolvedRect::new(0.0, 0.0, 640.0, 480.0);
    let mut chunk = scene.new_chunk(rect, Point::ZERO);
    chunk.push(solid(rect, 0xFFFFFF));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::new(40.0, 40.0, 200.0, 120.0),
        extent: ResolvedRect::new(40.0, 40.0, 200.0, 120.0),
        paint,
    });
    chunk.push(solid(ResolvedRect::new(40.0, 40.0, 200.0, 120.0), 0x303030));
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
    damage.push(ResolvedRect::new(0.0, 0.0, 640.0, 480.0));
    damage
}

/// A capture is a chain, not a level: the ledger must book every level it allocates, or the
/// figure that decides whether sharing and aliasing are worth it is wrong by the pyramid.
#[test]
fn a_backdrop_capture_is_booked_as_the_chain_it_allocates() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let mut renderer = WgpuRenderer::new(gpu);
    let mut blurred = Scene::new();
    card(
        &mut blurred,
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(Blur(16.0))])),
            ..LayerPaint::default()
        },
    );
    renderer
        .render_scene_offscreen(&blurred, Color::hex(0x101010), &full_damage())
        .expect("render");
    let with_capture = renderer.gpu_memory_report().allocated_bytes;

    let Some(gpu) = context() else {
        return;
    };
    let mut plain_renderer = WgpuRenderer::new(gpu);
    let mut plain = Scene::new();
    card(
        &mut plain,
        LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(Blur(0.0))])),
            ..LayerPaint::default()
        },
    );
    plain_renderer
        .render_scene_offscreen(&plain, Color::hex(0x101010), &full_damage())
        .expect("render");
    let without_capture = plain_renderer.gpu_memory_report().allocated_bytes;

    // The two scenes allocate the same content target and the same capture level 0; they differ
    // only in how many levels sit below it. So the delta is exactly the extra levels -- and a
    // booking that charges one level per capture makes it zero, without needing to know the
    // capture's own size.
    let delta = with_capture.saturating_sub(without_capture);
    assert!(
        delta > 0,
        "a sigma-16 capture booked the same {without_capture} bytes as a sigma-0 one: the \
         pyramid's levels are allocated but not booked"
    );
}

/// Depth is content-dependent: a popover opens four levels deep once and never again. The pool
/// must release what no frame reaches, or its peak is the process's peak.
#[test]
fn a_deep_frame_does_not_pin_its_targets_for_ever() {
    let _guard = gpu_guard();
    let Some(gpu) = context() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let mut renderer = WgpuRenderer::new(gpu);

    let mut deep = Scene::new();
    let mut chunk = deep.new_chunk(ResolvedRect::new(0.0, 0.0, 640.0, 480.0), Point::ZERO);
    chunk.push(solid(ResolvedRect::new(0.0, 0.0, 640.0, 480.0), 0x202020));
    for depth in 0..6u64 {
        chunk.push(SceneCommand::BeginLayer {
            id: LayerId(depth + 1),
            rect: ResolvedRect::new(10.0, 10.0, 400.0, 300.0),
            extent: ResolvedRect::new(10.0, 10.0, 400.0, 300.0),
            paint: LayerPaint::default(),
        });
    }
    for depth in (0..6u64).rev() {
        chunk.push(SceneCommand::EndLayer { id: LayerId(depth + 1) });
    }
    deep.push_chunk(chunk);
    renderer
        .render_scene_offscreen(&deep, Color::hex(0x101010), &full_damage())
        .expect("render");
    let deep_bytes = renderer.gpu_memory_report().allocated_bytes;

    let mut shallow = Scene::new();
    let mut chunk = shallow.new_chunk(ResolvedRect::new(0.0, 0.0, 640.0, 480.0), Point::ZERO);
    chunk.push(solid(ResolvedRect::new(0.0, 0.0, 640.0, 480.0), 0x202020));
    shallow.push_chunk(chunk);
    for _ in 0..140 {
        renderer
            .render_scene_offscreen(&shallow, Color::hex(0x101010), &full_damage())
            .expect("render");
    }
    let shallow_bytes = renderer.gpu_memory_report().allocated_bytes;
    assert!(
        shallow_bytes < deep_bytes,
        "six unreached layer depths still hold {deep_bytes} bytes against {shallow_bytes}: the \
         pool never releases a depth it stops reaching"
    );
}
