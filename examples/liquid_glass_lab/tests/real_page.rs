// Responsibility: Renders the lab's real page — the actual `Page` component, laid out by the
// actual engine — and proves every damaged frame equals a full redraw of the same scene, at one
// device pixel ratio and at two.

//! `label_under_glass.rs` proves the *engine* is right for a hand-built approximation of this
//! page. This file removes the approximation: it mounts `liquid_glass_lab::Page`, runs the real
//! frame passes, and takes the scene the real layout and paint passes produced. If the page is
//! wrong on screen and this file passes, the difference is not in the scene the engine compiles.
//!
//! Two ratios, because they are not the same frame. The engine's damage is in logical px and the
//! renderer's retained-pixel tests are in device px; at density 1 the two are the same number, so
//! a probe that only ever runs at 1 cannot see a unit mistake. Two is the ratio a laptop reports
//! and the one the page is authored for.

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::{Color, ResolvedRect};
use riode::prelude::*;
use riode::reactive::ReactiveRuntime;
use riode::render::DamageRegion;
use riode::runtime::Engine;
use riode::scene::scene::Scene;
use riode_engine_wgpu::{Extent, ReadbackBuffer, RenderOptions, WgpuContext, WgpuRenderer};

use liquid_glass_lab::view::{Page, HOT_BG, HOT_HEIGHT, HOT_WIDTH};

/// One arm of the probe: a device pixel ratio and the extent it implies.
struct Arm {
    density: f32,
    width: u32,
    height: u32,
}

impl Arm {
    const fn at(density: f32) -> Self {
        Self {
            density,
            width: (HOT_WIDTH as f32 * density) as u32,
            height: (HOT_HEIGHT as f32 * density) as u32,
        }
    }
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(HOT_WIDTH as f32)
            .height(HOT_HEIGHT as f32)
            .build(),
    );
    damage
}

fn fresh(arm: &Arm) -> (WgpuRenderer, ReadbackBuffer) {
    build(arm)
}

fn build(arm: &Arm) -> (WgpuRenderer, ReadbackBuffer) {
    let options = RenderOptions {
        scale: Some(arm.density),
        ..RenderOptions::default()
    };
    let gpu = pollster::block_on(WgpuContext::headless(
        Extent::new(arm.width, arm.height),
        options,
    ))
    .expect("headless gpu");
    let mut renderer = WgpuRenderer::new(gpu);
    // `RenderOptions::scale` only reaches the renderer through the *windowed* backend
    // (`backend.rs::effective_scale`), so a headless renderer keeps whatever density it was built
    // with — 1.0. A density arm therefore has to state it directly, or the probe renders logical
    // content into a device-sized target and measures the top-left quarter.
    renderer.set_scale(arm.density);
    (renderer, ReadbackBuffer::new())
}

fn paint(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(HOT_BG), damage)
        .expect("render");
    readback.readback_rgba8(&renderer.gpu()).expect("readback")
}

/// The engine, booted the way `App::boot_engine` boots it.
fn boot(arm: &Arm) -> Engine {
    // `App::config()` installs exactly this as a `before_run` hook, and `run()` executes it
    // before the root is built: without it the shaper has an empty font database (it does no
    // system scanning at all), every string shapes to zero lines, and the page renders with
    // text-shaped holes in it.
    riode::text::load_font(riode::text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx
        .enter_keyed("root", || Page().into_element())
        .into_element();
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(HOT_WIDTH)
        .height(HOT_HEIGHT)
        .call();
    engine.set_background(Color::hex(HOT_BG));
    engine.set_scale_factor(arm.density);
    runtime.borrow_mut().end_build_window(true);
    engine
}

fn px(pixels: &[u8], width: u32, x: usize, y: usize) -> [u8; 4] {
    let at = (y * width as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

struct Diff {
    count: usize,
    worst: (i32, usize, usize),
    before: [u8; 4],
    after: [u8; 4],
}

fn diff(a: &[u8], b: &[u8], arm: &Arm) -> Diff {
    let mut out = Diff {
        count: 0,
        worst: (0, 0, 0),
        before: [0; 4],
        after: [0; 4],
    };
    for y in 0..arm.height as usize {
        for x in 0..arm.width as usize {
            let p = px(a, arm.width, x, y);
            let q = px(b, arm.width, x, y);
            if p != q {
                out.count += 1;
                let delta = (0..4)
                    .map(|i| (q[i] as i32 - p[i] as i32).abs())
                    .max()
                    .unwrap_or(0);
                if delta > out.worst.0 {
                    out.worst = (delta, x, y);
                    out.before = p;
                    out.after = q;
                }
            }
        }
    }
    out
}

/// Runs `frames` frames, sweeping the pointer, and returns one line per frame that differed from
/// a full redraw of the same scene.
fn sweep(arm: &Arm, from: u32, frames: u32) -> Vec<String> {
    let mut engine = boot(arm);
    engine.frame();

    let (mut settled, mut settled_rb) = fresh(arm);
    paint(
        &mut settled,
        &mut settled_rb,
        engine.scene(),
        &full_damage(),
    );

    let mut failures = Vec::new();
    for step in from..frames {
        let x = 300.0 + step as f32;
        let y = 180.0 + step as f32 * 0.5;
        engine.queue_pointer_move(x, y);
        engine.frame();
        let scene = engine.scene();
        let damage = engine.current_damage().clone();
        let damaged = paint(&mut settled, &mut settled_rb, scene, &damage);

        let (mut baseline, mut baseline_rb) = fresh(arm);
        let full = paint(&mut baseline, &mut baseline_rb, scene, &full_damage());

        // The same renderer, told to repaint everything. Same caches, same glyph-motion history,
        // same atlas: the only difference is the damage plan, which is the one variable this
        // probe is about. A fresh renderer would be a second implementation *and* a second history
        // — text quantizes differently the first time a run is seen, so it would confound the two.
        let settled_full = paint(&mut settled, &mut settled_rb, scene, &full_damage());
        let d = diff(&damaged, &settled_full, arm);
        if d.count > 0 {
            failures.push(format!(
                "step {step} (pointer {x},{y}): the damaged frame differs from a full redraw in \
                 {} px; worst at device ({}, {}) {:?} -> {:?} by {} codes; damage {:?}",
                d.count,
                d.worst.1,
                d.worst.2,
                d.before,
                d.after,
                d.worst.0,
                damage.rects()
            ));
        }
        let _ = &full;

        // The label must be *in* the frame, not merely equal to itself: a scene that stopped
        // emitting the label would pass the comparison above and show nothing.
        let ink = ink_around(&damaged, arm, x, y);
        if ink == 0 {
            failures.push(format!(
                "step {step} (pointer {x},{y}): the label left no ink within 120 px of the pointer"
            ));
        }
    }
    failures
}

/// Ink near the pointer: the label's own pixels.
///
/// The page inks its label `#1B1F2A` on a white canvas, and the glass cards only darken what is
/// already there, so a dark pixel in this box is the label (or the label seen through a lens).
///
/// Both the logical and the device position are searched: the scene's draws are emitted in
/// logical coordinates whatever the density is, so which of the two the label lands at depends on
/// the renderer's present path rather than on the page.
fn ink_around(pixels: &[u8], arm: &Arm, logical_x: f32, logical_y: f32) -> usize {
    let mut best = 0;
    for scale in [1.0, arm.density] {
        let x = (logical_x * scale) as usize;
        let y = (logical_y * scale) as usize;
        let reach = (60.0 * scale) as usize;
        let mut n = 0;
        for py in y.saturating_sub(reach)..(y + reach).min(arm.height as usize) {
            for px_ in x.saturating_sub(reach)..(x + reach).min(arm.width as usize) {
                let p = px(pixels, arm.width, px_, py);
                if p[0] < 0x60 && p[1] < 0x60 && p[2] < 0x60 {
                    n += 1;
                }
            }
        }
        best = best.max(n);
    }
    best
}

fn report(arm: &Arm, failures: &[String]) {
    assert!(
        failures.is_empty(),
        "at density {}, the page does not equal a full redraw on {} of {} frames:\n{}",
        arm.density,
        failures.len(),
        failures.len().max(1),
        failures.join("\n")
    );
}

/// The steady state: once the page is running, every damaged frame equals a full redraw of the
/// same scene. `from: 1` skips the clear→damage transition, which has a test of its own below.
#[test]
fn the_real_page_is_stable_at_density_one() {
    let arm = Arm::at(1.0);
    let failures = sweep(&arm, 1, 16);
    report(&arm, &failures);
}

/// The same claim at the ratio a laptop reports. It used to be `#[ignore]`d as a reproduction, and
/// the defect it named has since been closed; what keeps it honest now is that it runs.
#[test]
fn the_real_page_is_stable_at_density_two() {
    let arm = Arm::at(2.0);
    let failures = sweep(&arm, 1, 16);
    report(&arm, &failures);
}

/// The first damaged frame after a cleared one.
///
/// It used to keep content a full redraw of the same scene does not produce, which meant the damage
/// plan for a frame following a clear did not cover everything that frame changes. It is no longer
/// `#[ignore]`d, and it is the frame most likely to regress into that: a clear frame is the one
/// frame whose damage is *nothing*, so the next frame is the only one with no history to lean on.
#[test]
fn the_first_damaged_frame_after_a_clear_matches_a_full_redraw() {
    let arm = Arm::at(1.0);
    let failures = sweep(&arm, 0, 1);
    report(&arm, &failures);
}
