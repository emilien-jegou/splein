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
use riode::scene::{chunk_base, lower_chunk, PlacedGlyphs, SceneSink};
use riode_engine_wgpu::{Extent, ReadbackBuffer, RenderOptions, WgpuContext, WgpuRenderer};

use liquid_glass_lab::view::{Page, HOT_BG, HOT_HEIGHT, HOT_WIDTH};

const DT: f32 = 1.0 / 60.0;
/// Two places the wheel is aimed, because a lens is not a passive rectangle: a card under the
/// pointer carries hover state, and its backdrop is whatever the page painted under it this frame.
const AIMS: [Point; 2] = [Point::new(590.0, 300.0), Point::new(180.0, 130.0)];
/// Where a drag takes hold: near the top of the page, so the pull has the whole window to travel
/// through and the pointer stays inside it.
const GRAB: Point = Point::new(590.0, 60.0);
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

    fn fresh(&self) -> (WgpuRenderer, ReadbackBuffer) {
        self.with(RenderOptions::default())
    }

    /// The arm that makes no claims: no retained layer, no replayed chunk, every pass materialised.
    ///
    /// This is the only ground truth a cache probe can have. A second *optimized* renderer shares
    /// the caches it is meant to be checked against, so a stale entry is served to both arms and
    /// they agree — which is how a whole family of frame bugs stayed invisible here.
    fn reference(&self) -> (WgpuRenderer, ReadbackBuffer) {
        self.with(RenderOptions {
            reference: true,
            ..RenderOptions::default()
        })
    }

    fn with(&self, options: RenderOptions) -> (WgpuRenderer, ReadbackBuffer) {
        let gpu = pollster::block_on(WgpuContext::headless(
            Extent::new(self.width, self.height),
            options,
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
        readback.readback_rgba8(&renderer.gpu()).expect("readback")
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

/// What one step feeds the engine.
///
/// A wheel and a drag are not the same gesture: a wheel asks for a distance, a drag *holds* the
/// content where the pointer put it. The band a drag can reach is therefore deeper than a wheel's,
/// and it is where the owner's report comes from.
enum Input {
    Wheel(WheelInfo),
    Grab(Point),
    Drag(Point),
    Release(Point),
}

type Steps = Vec<(&'static str, Option<Input>)>;

fn wheel(aim: Point, delta_y: f32, phase: GesturePhase) -> Input {
    Input::Wheel(WheelInfo {
        position: aim,
        delta_x: 0.0,
        delta_y,
        phase,
        precise: false,
        release: None,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    })
}

/// One wheel gesture: every notch, in order, then the release.
///
/// Positive `delta_y` is scroll-up intent, so a positive notch at the top of the page is what
/// reaches the band; a negative one walks down the page. The release is a zero-delta `Ended`, which
/// carries no delta but is the only word that says the fingers lifted.
fn wheel_steps(aim: Point) -> Steps {
    let mut out: Steps = Vec::new();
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

/// How far one drag step walks the pointer, in window px.
const DRAG_STEP: f32 = 70.0;
/// Drag steps before the pointer lifts. Together they are a pull of most of the window.
const DRAG_STEPS: usize = 10;

/// A drag that pulls the page past its top edge and lets go.
///
/// This is the gesture the owner reports: pull the content down from the top, hold it there, release.
/// It reaches a deeper band than a wheel can, because a drag *is* the position rather than a request
/// for one.
fn drag_steps(from: Point) -> Steps {
    let mut out: Steps = Vec::new();
    out.push(("grab", Some(Input::Grab(from))));
    let mut at = from;
    for _ in 0..DRAG_STEPS {
        at = Point::new(at.x, at.y + DRAG_STEP);
        out.push(("pull", Some(Input::Drag(at))));
    }
    out.push(("let go", Some(Input::Release(at))));
    for _ in 0..SETTLE_FRAMES {
        out.push(("settle", None));
    }
    out
}

/// Every glyph's device y in the frame's scene: the content's own position, read off the text.
struct GlyphYs(Vec<f32>);

impl SceneSink for GlyphYs {
    fn push_clip(&mut self, _c: &riode::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        self.0.push(
            g.transform
                .transform_point(Point::new(g.origin.x, g.origin.y))
                .y,
        );
    }
}

/// The topmost text on screen: where the page's first line actually is.
fn top_glyph(engine: &Engine) -> Option<f32> {
    let mut sink = GlyphYs(Vec::new());
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink.0.into_iter().fold(None, |acc: Option<f32>, y| {
        Some(acc.map_or(y, |a| a.min(y)))
    })
}

/// Runs the steps and returns one line per frame that broke a claim.
///
/// Two claims per frame: the damaged frame equals a full redraw of the same scene, and no layer's
/// own box went unpainted. The second is the one a pixel comparison can miss when both arms are
/// missing the same card.
fn sweep(arm: &Arm, steps: Steps) -> Vec<String> {
    let mut engine = boot(arm);
    engine.frame();

    let (mut kept, mut kept_rb) = arm.fresh();
    let (mut shadow, mut shadow_rb) = arm.fresh();
    let (mut truth, mut truth_rb) = arm.reference();
    let baseline = arm.paint(
        &mut shadow,
        &mut shadow_rb,
        engine.scene(),
        &arm.full_damage(),
    );
    arm.paint(&mut kept, &mut kept_rb, engine.scene(), &arm.full_damage());
    let rest_ink = arm.ink(&baseline);
    assert!(rest_ink > 1000, "the page inks nothing to begin with");

    let total = steps.len();
    let mut failures = Vec::new();
    for (index, (what, input)) in steps.into_iter().enumerate() {
        match input {
            Some(Input::Wheel(wheel)) => engine.queue_wheel_event(wheel),
            Some(Input::Grab(p)) => engine.queue_pointer_down(p.x, p.y),
            Some(Input::Drag(p)) => engine.queue_pointer_move(p.x, p.y),
            Some(Input::Release(p)) => engine.queue_pointer_up(p.x, p.y),
            None => {}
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

        if std::env::var("CHUNK_TRACE").is_ok() {
            for chunk in scene.iter() {
                let base = riode::scene::chunk_base(chunk);
                let origin = base.transform_point(Point::ZERO);
                eprintln!(
                    "chunk owner={:?} fresh={} bounds=({:.0},{:.0} {:.0}x{:.0}) origin=({:.2},{:.2}) placement=({:.2},{:.2})",
                    chunk.trace_owner.map(|o| o & 0xFFFF),
                    chunk.fresh,
                    chunk.bounds.x,
                    chunk.bounds.y,
                    chunk.bounds.width,
                    chunk.bounds.height,
                    origin.x,
                    origin.y,
                    chunk.placement.tx,
                    chunk.placement.ty,
                );
            }
        }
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

        // How much of the page is actually on screen, not merely equal to the other arm: both arms
        // render the *same* scene, so a scene that lost its cards makes them agree on nothing. The
        // floor is a quarter of the resting ink, which is well under what a scroll shows: measured
        // through a wheel the ink bottoms at 83k of a resting 167k (a page scrolled onto its empty
        // middle), and through a band at 114k. A page that lost its cards keeps the text only, which
        // is a twentieth of this page — so the floor separates the two by more than an octave.
        let inked = arm.ink(&got);
        if inked * 4 < rest_ink {
            failures.push(format!(
                "step {index}/{total} ({what}): the frame inks {inked} px against {rest_ink} at \
                 rest, so the page is not on screen"
            ));
        }
    }
    failures
}

fn report(arm: &Arm, what: &str, frames: usize, failures: &[String]) {
    assert!(
        failures.is_empty(),
        "at density {}, {what}: the page does not equal a full redraw on {} of {frames} frames:\n{}",
        arm.density,
        failures.len(),
        failures.join("\n")
    );
}

/// The ratios a window actually reports. `2.0` is the tidy one and `1.28` is the common one —
/// a fractional scale is where a layer's extent, a tile mask's edge and a device clip round
/// differently from each other, and an integer arm cannot see any of it.
const DENSITIES: [f32; 3] = [1.0, 2.0, 1.28];

#[test]
fn a_wheel_scroll_equals_a_full_redraw() {
    for density in DENSITIES {
        let arm = Arm::at(density);
        for aim in AIMS {
            let steps = wheel_steps(aim);
            let frames = steps.len();
            let failures = sweep(&arm, steps);
            report(&arm, &format!("a wheel at {aim:?}"), frames, &failures);
        }
    }
}

#[test]
fn a_dragged_band_equals_a_full_redraw() {
    for density in DENSITIES {
        let arm = Arm::at(density);
        let steps = drag_steps(GRAB);
        let frames = steps.len();
        let failures = sweep(&arm, steps);
        report(&arm, "a drag past the top", frames, &failures);
    }
}

/// The band is a *displacement of the content*, not a new position for it: let go and the page must
/// come back, and it must come back *by itself* — an event-driven loop only runs the frames the
/// engine asks for, so a spring that is still running while `has_active_motion` says no is a page
/// frozen mid-pull, waiting for the next mouse move to be finished.
#[test]
fn a_band_let_go_outside_the_window_still_returns() {
    let arm = Arm::at(1.0);
    let mut engine = boot(&arm);
    engine.frame();
    let rest = top_glyph(&engine).expect("the page draws text at rest");

    // The pointer walks out of the window and lets go there, which is what pulling a page down by
    // hand does: the hand travels further than the pane. A release the viewport never hears would
    // leave the axis held, and a held axis has no release to spring from.
    let mut at = GRAB;
    engine.queue_pointer_down(at.x, at.y);
    let mut deepest = rest;
    for _ in 0..40 {
        at = Point::new(at.x, at.y + DRAG_STEP);
        engine.queue_pointer_move(at.x, at.y);
        engine.advance(DT);
        engine.frame();
        if let Some(top) = top_glyph(&engine) {
            deepest = deepest.max(top);
        }
    }
    engine.queue_pointer_up(at.x, at.y);
    engine.advance(DT);
    engine.frame();

    let pulled = top_glyph(&engine).expect("the page draws text while pulled");
    assert!(
        pulled > rest + 40.0,
        "the drag never pulled the page anywhere: the topmost text is at {pulled:.1} against a \
         rest of {rest:.1}, so this probe is not driving a band"
    );

    // Now nothing but the engine's own motion: no input, and no frame the engine did not ask for.
    let mut frames = 0;
    loop {
        let Some(top) = top_glyph(&engine) else {
            panic!("the page stopped drawing text while the band was coming home")
        };
        if (top - rest).abs() <= 2.0 {
            break;
        }
        assert!(
            engine.has_active_motion(),
            "the band is still displaced {:.1} px ({top:.1} against a rest of {rest:.1}) and the \
             engine asks for no further frame after {frames} of them: the page freezes mid-pull",
            top - rest
        );
        assert!(
            frames < 120,
            "the band is still displaced {:.1} px after {frames} frames of its own motion",
            top - rest
        );
        engine.advance(DT);
        engine.frame();
        frames += 1;
    }
}
