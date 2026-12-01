// Diagnostic probe binary (roadmap-2): the REAL Page from this demo, headless.
//
// Renders through the WGPU offscreen raster path (persistent canvas, base
// wipe, chunk culling, atlas, and retained-pixel scroll shifts), reads the
// canvas back each frame, and reports the virtual list's row-band ink.
// It does not exercise surface acquisition, presentation, or extra damage.
//
// Knobs (env, read once):
// - RIODE_VIRTUAL_WHEEL_PX=<f32>  drive the virtual list like a wheel
//   (elements knob; 0/off = parked list).
// - RIODE_PROBE_SCALE=<f32>       device scale (default 1.0; use 2 to match
//   the user's HiDPI path).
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
    let wheel = std::env::var("RIODE_VIRTUAL_WHEEL_PX")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(0.0);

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

    // The virtual row's band in the REAL page layout (fixed heights stack
    // from the top): 5 blocks of 110 + 16 gaps under the header — measured
    // from the demo's own row compositions (VirtualScrollRow).
    let vsc_top: f32 = 28.0 + 96.0 + 20.0 + 8.0 + 24.0 + 110.0 * 4.0 + 16.0 * 4.0;
    let vsc_h: f32 = 110.0;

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
        if step % 4 == 0 || wheel != 0.0 {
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
        "probe done (scale={scale}, wheel={wheel}): the virtual band's ink share above is the raster-level verdict"
    );
}
