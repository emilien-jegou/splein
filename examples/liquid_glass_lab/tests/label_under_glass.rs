// Responsibility: Proves a damaged frame equals a full redraw for the lab's real frame shape —
// a moving text label under backdrop-reading glass cards.

//! Every report from the running lab has the same two shapes: *the label only appears sometimes*
//! and *the glass disappears while the card is still there*. Both are the same claim stated two
//! ways — a frame that does not equal a full redraw of the same scene — so that is what this file
//! asserts, over the shape the lab actually draws rather than over a synthetic minimum:
//!
//! - a white page,
//! - an ink text run placed at a moving position, drawn **before** the cards so their backdrop
//!   snapshots contain it (that is the lab's deliberate ordering: `view.rs` paints the label first
//!   so every card's lens has a word to bend),
//! - glass cards over it, each one a layer whose composite chain samples the backdrop 40 px to the
//!   right of each fragment, i.e. **outside its own box**.
//!
//! The property is the only one that matters and it is stated over the whole frame: after N
//! damaged frames the pixels must equal a fresh renderer's first frame of the same scene. It is
//! deliberately *not* "the card is still there" — a stale region, a missing composite and a wrong
//! capture all fail the same assertion, which is what makes it worth running.

use riode::foundation::{
    Chain, Color, Geo, LayerPaint, Needs, Outsets, Pass, Point, Reach, ResolvedRect,
};
use riode::paint::Fill;
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::glyph::{FontData, FontRef, GlyphLine, GlyphPoint, GlyphRun};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 420;
const H: u32 = 300;

const FONT: &[u8] = include_bytes!("../../../crates/primitives/assets/inter-var.ttf");

/// The label: `LABEL_BOX` square, centred on the pointer, exactly as `view.rs` places it.
const LABEL_BOX: f32 = 120.0;
const LABEL_Y: f32 = 128.0;
const LABEL_START_X: f32 = 150.0;
/// How far the label travels per frame. A whole number of device px, so the glyph raster phase
/// does not change: this probe is about the frame, not about sub-pixel phase.
const LABEL_STEP: f32 = 24.0;

/// The card, which the label passes underneath.
const CARD: (f32, f32, f32, f32) = (24.0, 60.0, 372.0, 180.0);
/// How far right of each fragment the card's pass samples, so the card's right-hand columns
/// display backdrop from 40 px beyond its box.
const LOOK: f32 = 40.0;

/// Writes the capture `LOOK` px to the right of each fragment, and declares that reach.
struct LookRight;

const LOOK_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(40.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

impl Pass for LookRight {
    fn body(&self) -> &'static str {
        LOOK_WGSL
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(LOOK))
    }
}

fn font() -> FontRef {
    FontRef::from(std::sync::Arc::new(FontData::new(
        "Inter",
        std::sync::Arc::new(FONT.to_vec()),
        0,
    )))
}

/// Glyph ids for `text` in the bundled font.
fn glyph_ids(text: &str) -> Vec<u32> {
    let face = swash::FontRef::from_index(FONT, 0).expect("Inter parses");
    let charmap = face.charmap();
    text.chars().map(|c| u32::from(charmap.map(c))).collect()
}

/// The word the card's lens has to bend: one line, in the bundled font, positioned relative to
/// the run's own origin.
fn label_run() -> GlyphRun {
    let size = 28.0;
    let ids = glyph_ids("glass");
    let advance = size * 0.55;
    GlyphRun {
        fonts: vec![font()],
        lines: vec![GlyphLine {
            font_size: size,
            align_offset: 0.0,
            glyphs: ids
                .iter()
                .enumerate()
                .map(|(i, id)| GlyphPoint {
                    id: *id,
                    x: i as f32 * advance,
                    y: size,
                    font: 0,
                    size,
                })
                .collect(),
        }],
    }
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

/// The lab's frame: page, then the label, then the card over it.
fn scene(label_x: f32) -> Scene {
    let mut scene = Scene::new();

    let mut page = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    page.push(solid(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        0xFFFFFF,
    ));
    scene.push_chunk(page);

    // The chunk's own origin is zero: the glyph command carries the placement, exactly as the
    // elements crate emits it (`text/paint.rs` passes `Point::ZERO` and bakes the pen into the
    // run). A non-zero chunk origin *and* a command origin place the text twice.
    let mut text = scene.new_chunk(
        ResolvedRect::builder()
            .x(label_x)
            .y(LABEL_Y)
            .width(LABEL_BOX)
            .height(LABEL_BOX)
            .build(),
        Point::ZERO,
    );
    text.push(SceneCommand::DrawGlyphs {
        origin: Point::new(label_x, LABEL_Y),
        run: std::sync::Arc::new(label_run()),
        color: Color::hex(0x1B1F2A),
        shadow: None,
    });
    scene.push_chunk(text);

    let card = ResolvedRect::builder()
        .x(CARD.0)
        .y(CARD.1)
        .width(CARD.2)
        .height(CARD.3)
        .build();
    let mut chunk = scene.new_chunk(card, Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card,
        extent: card,
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(LookRight)])),
            ..LayerPaint::default()
        },
    });
    // Transparent content, so the composite pass has geometry and the glass is what shows.
    chunk.push(SceneCommand::DrawSurface {
        rect: card,
        extent: card,
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);

    scene
}

/// The label's box at `x`, which is what a geometry plan produces for a move: the old box and the
/// new one.
fn label_damage(from: f32, to: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(from)
            .y(LABEL_Y)
            .width(LABEL_BOX)
            .height(LABEL_BOX)
            .build(),
    );
    if (to - from).abs() > f32::EPSILON {
        damage.push(
            ResolvedRect::builder()
                .x(to)
                .y(LABEL_Y)
                .width(LABEL_BOX)
                .height(LABEL_BOX)
                .build(),
        );
    }
    damage
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
    );
    damage
}

fn fresh() -> (WgpuRenderer, ReadbackBuffer) {
    let gpu = pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless gpu");
    (WgpuRenderer::new(gpu), ReadbackBuffer::new())
}

fn paint(
    renderer: &mut WgpuRenderer,
    readback: &mut ReadbackBuffer,
    scene: &Scene,
    damage: &DamageRegion,
) -> Vec<u8> {
    renderer
        .render_scene_offscreen(scene, Color::hex(0xFFFFFF), damage)
        .expect("render");
    readback.readback_rgba8(&renderer.gpu()).expect("readback")
}

fn px(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * W as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

/// Where and how much two frames differ.
struct Diff {
    count: usize,
    worst: (i32, usize, usize),
    first: [u8; 4],
    second: [u8; 4],
}

fn diff(a: &[u8], b: &[u8]) -> Diff {
    let mut out = Diff {
        count: 0,
        worst: (0, 0, 0),
        first: [0; 4],
        second: [0; 4],
    };
    for y in 0..H as usize {
        for x in 0..W as usize {
            let p = px(a, x, y);
            let q = px(b, x, y);
            if p != q {
                out.count += 1;
                let delta = (0..4)
                    .map(|i| (q[i] as i32 - p[i] as i32).abs())
                    .max()
                    .unwrap_or(0);
                if delta > out.worst.0 {
                    out.worst = (delta, x, y);
                    out.first = p;
                    out.second = q;
                }
            }
        }
    }
    out
}

/// Ink pixels inside `rect`: the label actually reaching the frame.
///
/// The box is the label's placement widened on the left, because a glyph quad is drawn from its
/// pen minus its own bearing: the first shape starts a little left of `label_x`.
fn ink_in(pixels: &[u8], rect: (f32, f32, f32, f32)) -> usize {
    let mut n = 0;
    for y in rect.1 as usize..(rect.1 + rect.3) as usize {
        for x in rect.0 as usize..(rect.0 + rect.2) as usize {
            let p = px(pixels, x, y);
            // The page is white and the ink is #1B1F2A: anything this dark is a glyph.
            if p[0] < 0x80 && p[1] < 0x80 && p[2] < 0x80 {
                n += 1;
            }
        }
    }
    n
}

/// The invariant, over three consecutive moves.
///
/// Three, not one: a frame that is right the first time and wrong the second is exactly what
/// "it flashes in sometimes" looks like, and a single-step probe cannot tell them apart.
#[test]
fn three_damaged_moves_equal_a_full_redraw() {
    const STEPS: usize = 3;
    let (mut renderer, mut readback) = fresh();
    let mut x = LABEL_START_X;
    paint(&mut renderer, &mut readback, &scene(x), &full_damage());

    for step in 1..=STEPS {
        let previous = x;
        x = LABEL_START_X + LABEL_STEP * step as f32;
        let damaged = paint(
            &mut renderer,
            &mut readback,
            &scene(x),
            &label_damage(previous, x),
        );

        let (mut reference, mut reference_rb) = fresh();
        let full = paint(&mut reference, &mut reference_rb, &scene(x), &full_damage());

        let d = diff(&damaged, &full);
        assert!(
            d.count == 0,
            "move {step}: the damaged frame differs from a full redraw in {} px; worst at \
             ({}, {}) {:?} -> {:?} by {} codes. The label is at x={x}, the card covers \
             {CARD:?} and samples {LOOK} px beyond its box.",
            d.count,
            d.worst.1,
            d.worst.2,
            d.first,
            d.second,
            d.worst.0,
        );
    }
}

/// The label must be *in* the frame, at its new position, on every damaged move.
///
/// Stated separately from the equality above because the two failures are different: a frame can
/// equal a full redraw and still be broken (both arms missing the label), and this one names the
/// label explicitly.
#[test]
fn the_label_reaches_the_frame_on_every_damaged_move() {
    let (mut renderer, mut readback) = fresh();
    let mut x = LABEL_START_X;
    paint(&mut renderer, &mut readback, &scene(x), &full_damage());
    assert!(
        ink_in(
            &paint(&mut renderer, &mut readback, &scene(x), &label_damage(x, x)),
            (x, LABEL_Y, LABEL_BOX, LABEL_BOX)
        ) > 0,
        "the label is not in the first frame at all, so the probe cannot see it move"
    );

    for step in 1..=3u32 {
        let previous = x;
        x = LABEL_START_X + LABEL_STEP * step as f32;
        let damaged = paint(
            &mut renderer,
            &mut readback,
            &scene(x),
            &label_damage(previous, x),
        );
        let ink = ink_in(&damaged, (x - 20.0, LABEL_Y, LABEL_BOX + 40.0, LABEL_BOX));
        assert!(
            ink > 0,
            "move {step}: the label is at x={x} and no ink reached the frame there"
        );
    }
}

/// The control: the card must actually show backdrop from outside its own box.
///
/// Without it, a frame that never repaints the card would pass both tests above.
#[test]
fn the_card_shows_backdrop_from_outside_its_box() {
    let (mut renderer, mut readback) = fresh();
    let start = paint(
        &mut renderer,
        &mut readback,
        &scene(LABEL_START_X),
        &full_damage(),
    );
    let (mut other, mut other_rb) = fresh();
    let moved = paint(
        &mut other,
        &mut other_rb,
        &scene(LABEL_START_X + LABEL_STEP * 2.0),
        &full_damage(),
    );

    // The card's column `x` shows backdrop from `x + LOOK`, so the label — drawn at
    // `LABEL_START_X` — appears in the card's columns `LABEL_START_X - LOOK` onwards.
    let xs =
        (LABEL_START_X as usize - LOOK as usize + 8)..(LABEL_START_X as usize - LOOK as usize + 64);
    let ys = (LABEL_Y as usize + 8)..(LABEL_Y as usize + 32);
    let mut differing = 0usize;
    for y in ys {
        for x in xs.clone() {
            if px(&start, x, y) != px(&moved, x, y) {
                differing += 1;
            }
        }
    }
    assert!(
        differing > 0,
        "the card does not display the backdrop from outside its own box, so a stale card \
         would be invisible to this file"
    );
}

#[test]
fn zz_where_is_the_ink() {
    let (mut renderer, mut readback) = fresh();
    let pixels = paint(
        &mut renderer,
        &mut readback,
        &scene(LABEL_START_X),
        &full_damage(),
    );
    let mut dark: Vec<(usize, usize)> = Vec::new();
    for y in 0..H as usize {
        for x in 0..W as usize {
            let p = px(&pixels, x, y);
            if p[0] < 0x80 && p[1] < 0x80 && p[2] < 0x80 {
                dark.push((x, y));
            }
        }
    }
    let xs: Vec<usize> = dark.iter().map(|p| p.0).collect();
    let ys: Vec<usize> = dark.iter().map(|p| p.1).collect();
    println!(
        "dark px = {}  x {}..{}  y {}..{}",
        dark.len(),
        xs.iter().min().copied().unwrap_or(0),
        xs.iter().max().copied().unwrap_or(0),
        ys.iter().min().copied().unwrap_or(0),
        ys.iter().max().copied().unwrap_or(0),
    );
    for y in (0..H as usize).step_by(20) {
        let row: String = (0..W as usize / 4)
            .map(|i| {
                let p = px(&pixels, i * 4, y);
                if p[0] > 0xF0 {
                    '.'
                } else if p[0] < 0x80 {
                    '#'
                } else {
                    '+'
                }
            })
            .collect();
        println!("{y:>3} {row}");
    }
}
