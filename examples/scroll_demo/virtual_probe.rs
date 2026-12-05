// Diagnostic probe binary (roadmap-2): the REAL Page from this demo, headless.
//
// Renders through the WGPU offscreen raster path (persistent canvas, base
// wipe, chunk culling, atlas, and retained-pixel scroll shifts), reads the
// canvas back each frame, and reports the virtual list's row-band ink.
// It does not exercise surface acquisition, presentation, or extra damage.
//
// Knobs (env, read once):
// - RIODE_PROBE_SCALE=<f32>       device scale (default 1.0; use 2 to match
//   the user's HiDPI path).
//
// The wheel driver this probe used (`RIODE_VIRTUAL_WHEEL_PX`) went with
// `VirtualScrollView`: the window is now app code in `windowed.rs`, so drive it by
// calling `ScrollWindow` — the probe only measures the parked page.
//
// This isolates offscreen rendering from compositor and window pacing; it
// does not establish that every pipeline stage is sound.

use riode::prelude::PropsWhen;
use std::cell::RefCell;
use std::rc::Rc;

use riode::dsl::IntoElement;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use scroll_demo::view::Page;

fn main() {
    let scale = std::env::var("RIODE_PROBE_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(1.0);

    let (w, h) = (
        (960.0 * scale).round() as u32,
        (1200.0 * scale).round() as u32,
    );
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || Page(PropsWhen::new()).into_element());
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, w, h);
    runtime.borrow_mut().end_build_window(true);

    // Warm-up: five frames settle initial layout, shaping, atlas.
    for _ in 0..5 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    // The band the probe samples, read from the layout the demo actually produced
    // instead of hand-summed from its row heights: the sum was a second source of
    // truth that reported a clean probe wherever it happened to land.
    let band = engine
        .nodes()
        .absolute_rect("virtual-band")
        .expect("the demo's virtual band is keyed `virtual-band` and laid out");
    let (vsc_top, vsc_h) = (band.y, band.height);

    let mut renderer = riode_engine_wgpu::WgpuRenderer::new(
        pollster::block_on(riode_engine_wgpu::WgpuContext::init_headless(w, h))
            .expect("headless gpu"),
    );
    renderer.set_scale(scale);
    let mut readback = riode_engine_wgpu::ReadbackBuffer::new();

    let base = engine.background();
    let base_rgb = [
        ((base.r) * 255.0) as u8,
        ((base.g) * 255.0) as u8,
        ((base.b) * 255.0) as u8,
    ];

    for step in 0..48 {
        engine.advance(1.0 / 60.0);
        let report = engine.frame();

        let _frame_trace = riode::runtime::frame_trace::enter(report.diagnostics.frame_index);
        renderer.apply_scroll_shifts(engine.current_damage().scroll_shifts());
        renderer
            .render_scene_offscreen(engine.scene(), base, engine.current_damage())
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        // Weigh the virtual row's band: how much of it is NOT background.
        let (x0, x1) = ((110.0 * scale) as usize, (w as f32 - 24.0 * scale) as usize);
        let (y0, y1) = (
            (vsc_top * scale) as usize,
            ((vsc_top + vsc_h) * scale) as usize,
        );
        let mut inked = 0u32;
        let mut total = 0u32;
        for y in y0..y1.min(h as usize) {
            for x in x0..x1.min(w as usize) {
                let p = (y * w as usize + x) * 4;
                let diff = pixels[p].abs_diff(base_rgb[0]) as u32
                    + pixels[p + 1].abs_diff(base_rgb[1]) as u32
                    + pixels[p + 2].abs_diff(base_rgb[2]) as u32;
                if diff > 12 {
                    inked += 1;
                }
                total += 1;
            }
        }
        if step % 4 == 0 {
            println!(
                "step={step:>2} laid={} chunks={} fresh={} layers={} mat_draws={} vsc_ink={}%",
                report.diagnostics.layout.laid_out,
                report.diagnostics.compile.chunks_emitted,
                report.diagnostics.compile.cached_chunks,
                report.diagnostics.compile.layers_opened,
                report.diagnostics.compile.surface_draws,
                (inked * 100) / total.max(1),
            );
        }
    }
    println!(
        "probe done (scale={scale}): the virtual band's ink share above is the raster-level verdict"
    );
}
