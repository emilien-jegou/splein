// Responsibility: Drives the lab's real page through real wheel input and proves every frame the
// scroll produces — the notches, the rubber band past the top, and the release — equals a full
// redraw of the same scene, at one device pixel ratio and at two.

//! `real_page.rs` sweeps the pointer and never scrolls; `band_repaint.rs` scrolls a hand-built list
//! of solid rectangles and has no page. This file is the intersection: `liquid_glass_lab::Page`,
//! laid out and painted by the real engine, moved by real wheel events, rendered by the real
//! renderer, against a full redraw of the very same scene.
//!
//! The page makes this the interesting seam. Its cursor label is pinned to the *window* while
//! living *inside* the scroll content: its y is compensated by the scroll offset, so the label must
//! not move while everything around it does. A frame that moves pixels by blitting the scroll
//! rectangle cannot tell that label from the cards, and a frame that repaints by damage cannot see
//! a node that did not change. Both halves of that are only visible with the real page.
//!
//! Its scrollbar is the other half of the same question, and it is what this file found: the thumb
//! is a sibling of the scrolled content *inside* the blitted box, so the blit carries its pixels by
//! the content's delta while the thumb moves by its own rate. The difference is a faint ghost below
//! the thumb that the next blit carries further — it accumulates until a full repaint clears it,
//! which is exactly a page that flashes while it scrolls.
//!
//! Two ratios, because they are not the same frame: the engine's damage is in logical px and the
//! renderer's retained-pixel moves are in device px. At density 1 the two are the same number, so a
//! probe that only ever runs there cannot see a unit mistake — and a scroll is exactly where a
//! logical band becomes a device band.
//!
//! Ground truth is a *shadow renderer*: a second renderer fed the very same scene every frame, told
//! to repaint all of it. It is not a fresh renderer per frame — that would be a second history, and
//! text quantizes differently the first time a run is seen. Painting the reference on the frame's
//! own renderer would be worse: the page's cards take their backdrop from the canvas, so the second
//! paint would read the first paint's pixels and the probe would measure that, not the frame.

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::{Color, Point, ResolvedRect};
use riode::input::{GesturePhase, WheelInfo};
use riode::prelude::*;
use riode::reactive::ReactiveRuntime;
use riode::render::DamageRegion;
use riode::runtime::Engine;
use riode::scene::scene::Scene;
use riode_engine_wgpu::{Extent, ReadbackBuffer, RenderOptions, WgpuContext, WgpuRenderer};

use liquid_glass_lab::view::{Page, HOT_BG, HOT_HEIGHT, HOT_WIDTH};

const DT: f32 = 1.0 / 60.0;
/// Two places the wheel is aimed, because a lens is not a passive rectangle: a card under the
/// pointer carries hover state, and its backdrop is whatever the page painted under it this frame.
const AIMS: [Point; 2] = [Point::new(590.0, 300.0), Point::new(180.0, 130.0)];
/// How many idle frames after the release the band takes to spring home.
const SETTLE_FRAMES: usize = 12;

/// One arm of the probe: a device pixel ratio and the surface it implies.
struct Arm {
    density: f32,
    width: u32,
    height: u32,
}

impl Arm {
    fn at(density: f32) -> Self {
        Self {
            density,
            width: (HOT_WIDTH as f32 * density) as u32,
            height: (HOT_HEIGHT as f32 * density) as u32,
        }
    }

    fn full_damage(&self) -> DamageRegion {
        let mut damage = DamageRegion::new();
        damage.push(ResolvedRect::new(
            0.0,
            0.0,
            HOT_WIDTH as f32,
            HOT_HEIGHT as f32,
        ));
        damage
    }

    fn fresh(&self) -> (WgpuRenderer, ReadbackBuffer) {
        let gpu = pollster::block_on(WgpuContext::headless(
            Extent::new(self.width, self.height),
            RenderOptions::default(),
        ))
        .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        // `RenderOptions::scale` only reaches the renderer through the windowed backend, so a
        // headless one keeps whatever density it was built with. An arm has to state it.
        renderer.set_scale(self.density);
        (renderer, ReadbackBuffer::new())
    }

    fn paint(
        &self,
        renderer: &mut WgpuRenderer,
        readback: &mut ReadbackBuffer,
        scene: &Scene,
        damage: &DamageRegion,
    ) -> Vec<u8> {
        renderer
            .render_scene_offscreen(scene, Color::hex(HOT_BG), damage)
            .expect("render");
        readback
            .readback_rgba8(&renderer.gpu())
            .expect("readback")
    }

    /// How far a frame is from the full redraw of the same scene, and where.
    fn diff(&self, a: &[u8], b: &[u8]) -> Diff {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut count = 0usize;
        for y in 0..self.height as usize {
            for x in 0..self.width as usize {
                let at = (y * self.width as usize + x) * 4;
                if a[at..at + 4] != b[at..at + 4] {
                    count += 1;
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        Diff {
            count,
            box_of: (x0, y0, x1, y1),
        }
    }

    /// Ink on the canvas: pixels meaningfully darker than the white page.
    ///
    /// The comparison above proves a frame *matches* a redraw; it cannot notice a scene that
    /// stopped emitting the label, because a full redraw of a label-less scene matches too. This
    /// counts what is on the canvas instead.
    fn ink(&self, pixels: &[u8]) -> usize {
        let mut n = 0;
        for i in 0..(self.width as usize * self.height as usize) {
            let at = i * 4;
            if pixels[at] < 0xE0 && pixels[at + 1] < 0xE0 {
                n += 1;
            }
        }
        n
    }
}

struct Diff {
    count: usize,
    box_of: (usize, usize, usize, usize),
}

/// The engine, booted the way `App::boot_engine` boots it.
fn boot(arm: &Arm) -> Engine {
    // `App::config()` installs this as a `before_run` hook: without it the shaper has an empty font
    // database, every string shapes to zero lines, and the page renders with text-shaped holes.
    text::load_font(text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || Page().into_element()).into_element();
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, HOT_WIDTH, HOT_HEIGHT);
    engine.set_background(Color::hex(HOT_BG));
    engine.set_scale_factor(arm.density);
    runtime.borrow_mut().end_build_window(true);
    engine
}

fn wheel(aim: Point, delta_y: f32, phase: GesturePhase) -> WheelInfo {
    WheelInfo {
        position: aim,
        delta_x: 0.0,
        delta_y,
        phase,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// One scroll gesture: every notch, in order, then the release.
///
/// Positive `delta_y` is scroll-up intent, so a positive notch at the top of the page is what
/// reaches the band; a negative one walks down the page. The release is a zero-delta `Ended`, which
/// carries no delta but is the only word that says the fingers lifted.
fn gestures(aim: Point) -> Vec<(&'static str, Option<WheelInfo>)> {
    let mut out: Vec<(&'static str, Option<WheelInfo>)> = Vec::new();
    for _ in 0..6 {
        out.push(("down", Some(wheel(aim, -120.0, GesturePhase::Moved))));
    }
    for _ in 0..6 {
        out.push(("back up", Some(wheel(aim, 120.0, GesturePhase::Moved))));
    }
    // Fast notches: a step that is a large fraction of a card, not a hair. A move this size is where
    // a blit and a strip stop being interchangeable by accident.
    for _ in 0..6 {
        out.push(("fast down", Some(wheel(aim, -400.0, GesturePhase::Moved))));
    }
    for _ in 0..6 {
        out.push(("fast up", Some(wheel(aim, 420.0, GesturePhase::Moved))));
    }
    // Past the top: the last notch reaches no further, so these accumulate as a band.
    for _ in 0..3 {
        out.push(("pull", Some(wheel(aim, 600.0, GesturePhase::Moved))));
    }
    out.push(("release", Some(wheel(aim, 0.0, GesturePhase::Ended))));
    for _ in 0..SETTLE_FRAMES {
        out.push(("settle", None));
    }
    out
}

/// Runs the gesture and returns one line per frame that differed from a full redraw.
fn sweep(arm: &Arm, aim: Point) -> Vec<String> {
    let mut engine = boot(arm);
    engine.frame();

    let (mut kept, mut kept_rb) = arm.fresh();
    let (mut shadow, mut shadow_rb) = arm.fresh();
    let baseline = arm.paint(&mut shadow, &mut shadow_rb, engine.scene(), &arm.full_damage());
    arm.paint(&mut kept, &mut kept_rb, engine.scene(), &arm.full_damage());
    assert!(
        arm.ink(&baseline) > 1000,
        "the page inks nothing to begin with"
    );

    let steps = gestures(aim);
    let total = steps.len();
    let mut failures = Vec::new();
    for (index, (what, input)) in steps.into_iter().enumerate() {
        if let Some(wheel) = input {
            engine.queue_wheel_event(wheel);
        }
        engine.advance(DT);
        engine.frame();

        let scene = engine.scene();
        let damage = engine.current_damage().clone();
        // The order the present path uses: move the retained pixels the frame says moved, then
        // paint what the frame says is damaged.
        kept.apply_scroll_shifts(damage.scroll_shifts());
        let got = arm.paint(&mut kept, &mut kept_rb, scene, &damage);
        let want = arm.paint(&mut shadow, &mut shadow_rb, scene, &arm.full_damage());

        let d = arm.diff(&got, &want);
        if d.count > 0 {
            let (x0, y0, x1, y1) = d.box_of;
            failures.push(format!(
                "step {index}/{total} ({what}): {} px of the damaged frame differ from a full \
                 redraw, box ({x0},{y0})..({x1},{y1}); {} shift(s); damage {:?}",
                d.count,
                damage.scroll_shifts().len(),
                damage.rects(),
            ));
        }

        // A layer's intermediate is cleared before it is painted, so a pass that reads its own box
        // has to have written that box this frame. An unpainted texel there is transparent where a
        // full redraw has content: a card body gone while its label stays. That is not a pixel
        // comparison to make — it is a structural claim the renderer already audits for us.
        let coverage = kept.last_coverage();
        if coverage.intermediate_px > 0.5 {
            failures.push(format!(
                "step {index}/{total} ({what}): {:.1} px² of a layer's own box went unpainted \
                 (first {:?}), so its source was transparent where a full redraw has content",
                coverage.intermediate_px, coverage.first_defect,
            ));
        }

        let inked = arm.ink(&got);
        if inked < 1000 {
            failures.push(format!(
                "step {index}/{total} ({what}): the frame inks {inked} px, so the page is not on \
                 screen"
            ));
        }
    }
    failures
}

fn report(arm: &Arm, aim: Point, failures: &[String]) {
    assert!(
        failures.is_empty(),
        "at density {} with the wheel at {aim:?}, the scrolled page does not equal a full redraw \
         on {} of {} frames:\n{}",
        arm.density,
        failures.len(),
        gestures(aim).len(),
        failures.join("\n")
    );
}

#[test]
fn a_scrolled_page_equals_a_full_redraw_at_density_one() {
    let arm = Arm::at(1.0);
    for aim in AIMS {
        report(&arm, aim, &sweep(&arm, aim));
    }
}

#[test]
fn a_scrolled_page_equals_a_full_redraw_at_density_two() {
    let arm = Arm::at(2.0);
    for aim in AIMS {
        report(&arm, aim, &sweep(&arm, aim));
    }
}
