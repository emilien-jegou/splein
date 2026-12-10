// Responsibility: The glass workload's scene: a moving backdrop under a grid of frosted,
// refracting cards, which is the frame shape the effect and capture work exists for.

use riode::prelude::*;
use riode_primitives::props::*;

pub const WIDTH: u32 = 1024;
pub const HEIGHT: u32 = 760;
pub const BG: u32 = 0x11131C;
/// The animation rate of the backdrop, in cycles per second.
///
/// Slow enough to be a plausible product animation, fast enough that the backdrop under every card
/// is a *different* capture every frame — which is what makes this a test of the effect path rather
/// than of the caches: nothing behind a card is unchanged, so nothing about it may be reused.
pub const MOTION_HZ: f32 = 0.19;
/// What a card asks the glass primitive for, recorded with the run so a number can be attributed.
pub const QUALITY: &str = "frost 20 · refraction 60 · depth 48 · dispersion 60 · splay 40";

const COLUMNS: usize = 5;
const ROWS: usize = 4;
const CARD_W: f32 = 260.0;
const CARD_H: f32 = 180.0;
const ORB: f32 = 360.0;
const INK: u32 = 0x1A1D29;

/// Cards on screen, overridable through the scenario's `cards` parameter.
pub fn cards() -> usize {
    std::env::var("RIODE_BENCH_PARAM_CARDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(COLUMNS * ROWS)
}

/// One placed card: its box, and the label it carries.
#[derive(Clone)]
struct Slot {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: String,
    subtitle: String,
}

/// A deterministic value in `0.0..1.0` from a salt and an index.
///
/// Scattered placement has to be reproducible: a benchmark that lays its elements out differently
/// every run measures a different frame. This is a hash, not a random number generator, so the
/// layout is a pure function of `(index, salt)` and a rerun replays it exactly.
/// A frame clock's seconds as the `f32` an animation angle is computed in.
///
/// The clock is `f64` and the geometry is `f32`; the narrowing is the engine's own precision,
/// stated once here.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the animation pipeline is `f32` and this is the one door into it"
)]
fn seconds_of(seconds: f64) -> f32 {
    seconds as f32
}

fn jitter(index: usize, salt: u32) -> f32 {
    let mut x = u32::try_from(index).unwrap_or(u32::MAX).wrapping_mul(0x9E37_79B9)
        ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x % 1000) as f32 / 1000.0
}

/// Cards scattered over the whole window on a jittered, stratified layout.
///
/// A regular grid puts every card at the same height as its neighbours and every gap at the same
/// size, which is not the frame a product draws: an overlay is a dock, a panel, two windows and a
/// tooltip, at unrelated positions and sizes. The window is divided into one cell per card, each
/// card is sized and offset inside its own cell, so the result covers the surface (the backdrop is
/// sampled from everywhere) without two cards landing on each other (which would make one card's
/// composite part of another's capture, a different measurement).
fn slots() -> Vec<Slot> {
    let count = cards().max(1);
    let columns = count.min(COLUMNS);
    let rows = count.div_ceil(COLUMNS);
    let cell_w = WIDTH as f32 / columns as f32;
    let cell_h = HEIGHT as f32 / rows as f32;
    (0..count)
        .map(|index| {
            let column = index % COLUMNS;
            let row = index / COLUMNS;
            let scale = 0.78 + 0.22 * jitter(index, 7);
            let w = (CARD_W * scale).min(cell_w - 24.0);
            let h = (CARD_H * scale).min(cell_h - 24.0);
            let slack_x = (cell_w - w - 12.0).max(0.0);
            let slack_y = (cell_h - h - 12.0).max(0.0);
            Slot {
                x: column as f32 * cell_w + 6.0 + slack_x * jitter(index, 11),
                y: row as f32 * cell_h + 6.0 + slack_y * jitter(index, 23),
                w,
                h,
                title: format!("GLASS {:02}", index + 1),
                subtitle: "frost 20 · dispersion 60".to_owned(),
            }
        })
        .collect()
}

#[component(name = "glass_bench::Page")]
pub fn Page() -> impl IntoElement {
    // One clock for every moving thing, so the backdrop is a deterministic function of the frame
    // and a rerun of the same scenario replays the same animation.
    let clock = use_frame_clock();
    let angle = clock.map(|seconds| seconds_of(seconds) * std::f32::consts::TAU * MOTION_HZ);
    let sweep = |amplitude: f32, speed: f32, phase: f32| {
        angle.map(move |angle| amplitude * (angle * speed + phase).sin())
    };

    let plan = slots();

    // The shorthand is a macro, so it cannot expand inside a `for` body's braces: one card's
    // value is built once and cloned per item, which is also what the run records.
    let card_glass = riode_primitives::glass_shorthand!(
        backend: Baseline, angle: -45, sheen: 0.8, refraction: 60,
        depth: 48, dispersion: 60, frost: 20, splay: 40
    );
    view! {
        <g w="fill" h="fill" fill=BG>
            // The backdrop: three large discs crossing the window on different periods. They are
            // what a card's snapshot contains, so the colour under a card changes every frame and
            // every capture is a fresh one.
            <g absolute x={sweep(300.0, 1.0, 0.0).map(|dx| 140.0 + dx)}
               y={sweep(210.0, 1.3, 1.1).map(|dy| 260.0 + dy)}
               w=ORB h=ORB rounded={ORB / 2.0} fill={0xFF8C00} />
            <g absolute x={sweep(320.0, 0.8, 2.2).map(|dx| 460.0 + dx)}
               y={sweep(240.0, 1.1, 0.4).map(|dy| 140.0 + dy)}
               w=ORB h=ORB rounded={ORB / 2.0} fill={0x2FB6C9} />
            <g absolute x={sweep(280.0, 1.4, 3.4).map(|dx| 240.0 + dx)}
               y={sweep(200.0, 0.9, 2.8).map(|dy| 440.0 + dy)}
               w=ORB h=ORB rounded={ORB / 2.0} fill={0xC93FA0} />

            for (_index, slot) in plan key={.title.clone()} {
                // An absolute child is placed by its *margin* against the parent's box
                // (`resolve_absolute_child`), not by `x`/`y`: those are a pose translate, meant for
                // animation. Twelve cards given only `x`/`y` all resolve to the origin.
                <col absolute ml={slot.x} mt={slot.y} w={slot.w} h={slot.h}
                   glass={card_glass.clone()}
                   p=14.0 gap=4.0>
                    <text fs=13.0 fw=700 color=INK>{slot.title}</text>
                    <text fs=10.0 color=INK>{slot.subtitle}</text>
                </col>
            }
        </g>
    }
}
