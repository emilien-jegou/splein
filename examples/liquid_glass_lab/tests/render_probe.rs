// Responsibility: Headless render probe. Drives the engine's real offscreen path over a
// known backdrop and reports what each converted stage actually puts on screen, so a
// stage that renders nonsense is caught by numbers instead of by eye.

use riode::foundation::{Chain, Color, LayerPaint, Needs, Pass, Point, ResolvedRect};
use riode::paint::{Fill, Glass};
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const W: u32 = 480;
const H: u32 = 320;
/// The glass card, device px.
const CARD: (f32, f32, f32, f32) = (120.0, 80.0, 240.0, 160.0);
/// A 12 px black strip straddling the left rim band, and a control strip far inside.
const NEAR_STRIP: (f32, f32) = (120.0, 132.0);
const CTRL_STRIP: (f32, f32) = (240.0, 246.0);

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

fn px(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let s = &pixels[(y * W as usize + x) * 4..][..4];
    [s[0], s[1], s[2], s[3]]
}

/// White page, two black strips for the lens to bend, then the card's layer.
fn scene_with(page: u32, stages: Vec<Box<dyn Pass>>) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    // A drawn white page, not the clear colour: the backdrop snapshot must contain it.
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(page).into()),
            ..LayerPaint::default()
        },
    });
    for (x0, x1) in [NEAR_STRIP, CTRL_STRIP] {
        chunk.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::builder()
                .x(x0)
                .y(60.0)
                .width(x1 - x0)
                .height(200.0)
                .build(),
            extent: ResolvedRect::builder()
                .x(x0)
                .y(60.0)
                .width(x1 - x0)
                .height(200.0)
                .build(),
            paint: LayerPaint {
                surface: Some(Fill::solid(0x000000).into()),
                ..LayerPaint::default()
            },
        });
    }
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(stages)),
            ..LayerPaint::default()
        },
    });
    // Transparent content: the quad exists so the composite pass has geometry, and the
    // glass is what shows through it. `Fill::solid(0x00000000)` is *opaque black* -- a
    // zero alpha needs the explicit constructor.
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

struct Report {
    face: [u8; 4],
    alpha_at: Vec<(usize, u8)>,
    near_strip_x: Option<f32>,
    ctrl_strip_x: Option<f32>,
    min: u8,
    max: u8,
    mean: f32,
}

fn centroid_dark(pixels: &[u8], row: usize, from: usize, to: usize) -> Option<f32> {
    let mut sum = 0.0;
    let mut n = 0.0;
    for x in from..to {
        let p = px(pixels, x, row);
        if p[3] > 128 && (p[0] as f32 + p[1] as f32 + p[2] as f32) < 200.0 {
            sum += x as f32;
            n += 1.0;
        }
    }
    (n > 0.0).then(|| sum / n)
}

fn measure(pixels: &[u8]) -> Report {
    let row = 160;
    let mut min = 255u8;
    let mut max = 0u8;
    let mut sum = 0.0;
    let mut n = 0.0;
    for y in (CARD.1 as usize + 20)..(CARD.1 as usize + 140) {
        for x in (CARD.0 as usize + 20)..(CARD.0 as usize + 220) {
            let p = px(pixels, x, y);
            for c in &p[..3] {
                min = min.min(*c);
                max = max.max(*c);
                sum += *c as f32;
                n += 1.0;
            }
        }
    }
    Report {
        face: px(pixels, 200, row),
        alpha_at: [121, 124, 128, 134, 160]
            .iter()
            .map(|&x| (x, px(pixels, x, row)[3]))
            .collect(),
        near_strip_x: centroid_dark(pixels, row, 118, 170),
        ctrl_strip_x: centroid_dark(pixels, row, 230, 260),
        min,
        max,
        mean: sum / n,
    }
}

/// A solid page and the card, nothing else: one colour for a grade to work on.
fn scene_solid(page: u32, stages: Vec<Box<dyn Pass>>) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(page).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(stages)),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// A white page with one black vertical marker between `marker` and `marker.1`, full height.
///
/// A marker rather than an edge: the lens pulls its tap *inward*, so an inverse map of a step is
/// another step and measures nothing. A black interval appears where the fragment's tap lands on
/// it, which is a fragment-side interval far from the marker itself.
fn scene_with_marker(marker: (f32, f32), stages: Vec<Box<dyn Pass>>) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFFFFFF).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(marker.0)
            .y(0.0)
            .width(marker.1 - marker.0)
            .height(H as f32)
            .build(),
        extent: ResolvedRect::builder()
            .x(marker.0)
            .y(0.0)
            .width(marker.1 - marker.0)
            .height(H as f32)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0x000000).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(stages)),
            ..LayerPaint::default()
        },
    });
    // Transparent content: the quad exists so the composite pass has geometry.
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        extent: ResolvedRect::builder()
            .x(CARD.0)
            .y(CARD.1)
            .width(CARD.2)
            .height(CARD.3)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn render(name: &'static str, page: u32, stages: Vec<Box<dyn Pass>>) -> Vec<u8> {
    render_any(name, page, scene_with(page, stages))
}

fn render_any(name: &'static str, page: u32, scene: Scene) -> Vec<u8> {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(&scene, Color::hex(0xFFFFFF), &full_damage())
            .expect("render");
        let pixels = readback.readback_rgba8(&renderer.gpu()).expect("readback");
        println!("--- {name} page={page:#08x}");
        let r = measure(&pixels);
        println!(
            "    face(200,160)={:?}  min={} max={} mean={:.1}",
            r.face, r.min, r.max, r.mean
        );
        println!("    alpha {:?}", r.alpha_at);
        println!(
            "    strip centroid: near={:?} (truth 126)   ctrl={:?} (truth 243)",
            r.near_strip_x, r.ctrl_strip_x
        );
        let mut row = String::new();
        for x in [118, 120, 122, 126, 132, 140, 160, 200, 238, 243, 250] {
            let p = px(&pixels, x, 160);
            row.push_str(&format!("{x}:({},{},{},{}) ", p[0], p[1], p[2], p[3]));
        }
        println!("    row160 {row}");
        pixels
    })
}

/// `return c`: the control that proves the backdrop reaches the stage at all.
struct PassThrough;

impl Pass for PassThrough {
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &riode::foundation::Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
}

/// A flat backdrop must give a flat face.
///
/// Every one of these recipes blurs and refracts *locally*, so a uniform page cannot
/// produce structure inside the panel. This is the guard for a sheen or normal term
/// saturating across the whole face: RN 27's key fill painted a hard bowtie there
/// (`(171,156,173)` against a `(255,255,255)` wedge, straight edges along the diagonals),
/// because the normal it multiplies is `f/|grad f|` of a 6.5 superellipse -- dominated by
/// whichever axis is larger, so a staircase rather than a smooth field.
#[test]
fn a_flat_backdrop_gives_a_flat_face() {
    // Inside the card, clear of both strips (x 120..132 and 240..246).
    let (x0, x1, y0, y1) = (150usize, 236usize, 110usize, 210usize);
    let stages: Vec<(&str, Vec<Box<dyn Pass>>)> = vec![
        (
            "android",
            vec![Box::new(liquid_glass_lab::labs::LabAndroid::new())],
        ),
        ("kit", vec![Box::new(liquid_glass_lab::labs::LabKit::new())]),
        (
            "rn26",
            vec![Box::new(liquid_glass_lab::labs::LabMac26::new())],
        ),
        (
            "rn27",
            vec![Box::new(liquid_glass_lab::labs::LabMac27::new())],
        ),
    ];
    for (name, boxes) in stages {
        let pixels = render(name, 0xFFFFFF, boxes);
        let mut lo = [255u8; 3];
        let mut hi = [0u8; 3];
        for y in y0..y1 {
            for x in x0..x1 {
                let p = px(&pixels, x, y);
                for c in 0..3 {
                    lo[c] = lo[c].min(p[c]);
                    hi[c] = hi[c].max(p[c]);
                }
            }
        }
        let spread = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        assert!(
            spread.iter().all(|d| *d <= 20),
            "{name}: a flat page produced a {spread:?} spread inside the panel (lo {lo:?}, hi {hi:?})"
        );
    }
}

/// What the probe guards, having watched all three fail in turn.
///
/// The control is `return c`: if it does not reproduce the page exactly, the scene or the
/// plumbing is wrong and nothing below means anything.
#[test]
fn every_stage_paints_a_plausible_panel() {
    let page = 0xFFFFFF;
    let control = render("pass", page, vec![Box::new(PassThrough)]);
    assert_eq!(
        px(&control, 200, 160),
        [255, 255, 255, 255],
        "control must reproduce the page"
    );

    let stages: Vec<(&str, Vec<Box<dyn Pass>>)> = vec![
        (
            "android",
            vec![Box::new(liquid_glass_lab::labs::LabAndroid::new())],
        ),
        ("kit", vec![Box::new(liquid_glass_lab::labs::LabKit::new())]),
        (
            "rn26",
            vec![Box::new(liquid_glass_lab::labs::LabMac26::new())],
        ),
        (
            "rn27",
            vec![Box::new(liquid_glass_lab::labs::LabMac27::new())],
        ),
    ];

    for (name, stages) in stages {
        let pixels = render(name, page, stages);
        let face = px(&pixels, 200, 160);
        assert_eq!(face[3], 255, "{name}: panel must be opaque at its centre");
        // A glass panel over a white page has to stay light. A material that maps white to
        // 0.3 luma is the smoked slab this guard exists to catch, and a material that maps
        // it to 0 is a black card.
        let luma = (face[0] as f32 + face[1] as f32 + face[2] as f32) / 3.0;
        assert!(
            (96.0..=255.0).contains(&luma),
            "{name}: face over a white page is {face:?} (luma {luma:.0}), which is a slab"
        );
        // And it must not be a flat fill: the page has a black strip inside the card.
        let over_strip = px(&pixels, 243, 160);
        // Saturating: a panel whose face is 255 would otherwise overflow the comparison, which
        // is how this guard read as a panic instead of a failure.
        let near = face[0].saturating_sub(4);
        let far = face[0].saturating_add(4);
        assert!(
            over_strip[0] < near || over_strip[0] > far,
            "{name}: the backdrop strip is invisible through the panel"
        );
    }
}

/// A1's gate: the lens's gradient is unit, so the marker appears a rim-pixel inside.
///
/// `Refraction.agsl:54` normalises `gradSd + depthEffect·normalize(centered)`. Both terms are unit
/// vectors, so the un-normalised sum carries `|raw| = 2·cos(θ/2)` — exact on the diagonal and 2 at
/// mid-side, which is where this card's band is widest. Two audits missed it because the prose
/// beside the line argues the tap "moves inward", and the reach probe cannot see it either: an
/// inward tap reads the same capture either way. What changes is how far inward, and only the
/// marker's *appearance position* can see that.
///
/// The card's left rim is at 120, `half_min = 80`, so the lab's `amount = 0.4 · half_min = 32`
/// and its band `0.2 · half_min = 16`. A black marker at 140..150 is seen by the fragment whose
/// tap lands on it. With the gradient unit that is x = 120, the first pixel inside the rim — the
/// tap reaches `120.5 + 0.75 · 32 = 144.5`. With the gradient doubled it is x = 123..125 instead,
/// and 120..122 are white. So the two-sided assertion *is* the gradient's length: dark at the rim,
/// page-white four pixels in. Measured, not derived: those are the two rows the probe printed.
#[test]
fn the_lens_displaces_by_its_amount_and_not_twice_it() {
    let stages: Vec<Box<dyn Pass>> = vec![Box::new(liquid_glass_lab::labs::LabAndroid::new())];
    let pixels = render_any(
        "android-marker",
        0xFFFFFF,
        scene_with_marker((140.0, 150.0), stages),
    );
    assert!(
        px(&pixels, 145, 160)[0] < 60,
        "the marker is not on the page at all"
    );
    assert!(
        px(&pixels, 120, 160)[0] < 60,
        "the rim does not see the marker: the tap is not reaching `amount` inward"
    );
    assert!(
        px(&pixels, 124, 160)[0] > 200,
        "the marker's appearance reaches four pixels into the band: the tap is landing \
         `2·amount` inward, so the gradient is not unit"
    );
}

/// A3's gate: Android's saturation matrix runs on **encoded** values, as Skia's does.
///
/// Upstream is `colorControlsColorFilter(saturation = 1.5)` in a Skia effect chain, so `content`
/// hands the AGSL an sRGB image and the matrix sees what Skia sees. This port graded linear light
/// — the one deviation that made Android disagree with its three siblings *in the same frame* —
/// and no test could see it while nothing crossed the boundary.
///
/// The identity is exact enough to assert on: for a card over one flat colour the whole path is
/// `byte → linear → encode → matrix → decode → byte`, so the readback equals the matrix applied to
/// the input byte, to a code. Over `0x993366` that is `(191, 38, 115)`; graded in linear light the
/// same page gives `(175, 0, 108)`, so the probe computes *both* and requires the measurement to
/// sit on one and clear of the other. If the two ever converge it fails as blind rather than as
/// wrong.
#[test]
fn android_grades_in_encoded_space() {
    const PAGE: u32 = 0x993366;
    let stages: Vec<Box<dyn Pass>> = vec![Box::new(liquid_glass_lab::labs::LabAndroid::new())];
    let pixels = render_any("android-grade", PAGE, scene_solid(PAGE, stages));
    let got = px(&pixels, 200, 160);

    // `vibrancy(1.5)`: `colorControlsColorFilter(saturation = 1.5)`, contrast 1, brightness 0.
    let saturated = |v: [f32; 3]| -> [f32; 3] {
        let inv = 1.0 - 1.5;
        let (lr, lg, lb) = (0.213 * inv, 0.715 * inv, 0.072 * inv);
        let [r, g, b] = v;
        [
            (lr + 1.5) * r + lg * g + lb * b,
            lr * r + (lg + 1.5) * g + lb * b,
            lr * r + lg * g + (lb + 1.5) * b,
        ]
    };
    let decode = |c: f32| -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let encode = |c: f32| -> f32 {
        if c <= 0.0031308 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    };
    let bytes = |v: [f32; 3]| -> [i32; 3] {
        let out = saturated(v);
        [
            (out[0].clamp(0.0, 1.0) * 255.0).round() as i32,
            (out[1].clamp(0.0, 1.0) * 255.0).round() as i32,
            (out[2].clamp(0.0, 1.0) * 255.0).round() as i32,
        ]
    };
    let src = [
        ((PAGE >> 16) & 0xFF) as f32 / 255.0,
        ((PAGE >> 8) & 0xFF) as f32 / 255.0,
        (PAGE & 0xFF) as f32 / 255.0,
    ];
    let encoded = bytes(src);
    let linear = bytes([decode(src[0]), decode(src[1]), decode(src[2])]).map(|c| {
        // The linear arm's output is a *linear* colour, which the framebuffer encodes again.
        (encode(c as f32 / 255.0) * 255.0).round() as i32
    });
    let distance = |want: [i32; 3]| -> i32 {
        (0..3)
            .map(|i| (got[i] as i32 - want[i]).abs())
            .max()
            .unwrap_or(0)
    };
    assert!(
        distance(encoded) <= 2,
        "the card shows {:?}; graded on encoded values it is {encoded:?}",
        &got[..3]
    );
    assert!(
        distance(linear) > 10,
        "the probe cannot tell the two spaces apart over this page ({:?} against {linear:?})",
        &got[..3]
    );
}

/// The variable blur's radius comes from a ramp, so the two halves of this guard are one
/// assertion: the band is *blurred* and the far side of the same card is *not*.
///
/// The card runs 80..240 with the ramp on its bottom edge over a 140 px band, so y 95 is outside
/// the band and y 235 is five pixels from the edge. The 12 px strip sits on x 120..132 in both
/// rows: at the top it must stay black, at the bottom a sigma of ~35 has to wash it out.
#[test]
fn the_variable_blur_blurs_its_band_and_leaves_the_far_side_sharp() {
    let stages: Vec<Box<dyn Pass>> = vec![Box::new(liquid_glass_lab::labs::LabScrollEdge::new())];
    let pixels = render("scroll_edge", 0xFFFFFF, stages);
    let sharp = px(&pixels, 126, 95)[0] as i32;
    let blurred = px(&pixels, 126, 235)[0] as i32;
    assert!(
        sharp <= 24,
        "the strip is not under the card away from the band: {sharp}"
    );
    assert!(
        blurred > sharp + 80,
        "the band left the strip at {blurred} against {sharp}: the ramp is not driving the sigma"
    );
}

/// The baseline's frost has to reach the panel *body*.
///
/// `frost` is a Gaussian on the captured backdrop, and the whole panel is meant to carry it.
/// This went wrong twice over: the body factor was `(1 - e)^2`, which is 1 at the rim and 0
/// in the interior -- the inverse of the comment beside it, so only a thin edge band was
/// ever frosted -- and the frost then read level 0 of the capture, which stopped being a
/// pre-blurred copy once the pyramid arrived. Either one leaves the panel sharp, and "I don't
/// see the blur" is exactly what that looks like.
///
/// The probe puts a 6 px black strip deep inside the card and compares its contrast with the
/// page around it: a frost of 36 is a sigma of ~12 device px, so the strip has to wash out.
#[test]
fn the_baseline_frost_blurs_the_panel_body() {
    let glass = |frost: f32| -> Vec<Box<dyn Pass>> {
        vec![Box::new(Glass::builder().frost(frost).build())]
    };
    let sharp = render("frost0", 0xFFFFFF, glass(0.0));
    let frosted = render("frost20", 0xFFFFFF, glass(36.0));
    // Inside the strip and on the page 4 px to its left, both deep in the flat body.
    let contrast =
        |pixels: &[u8]| -> i32 { px(pixels, 243, 160)[0] as i32 - px(pixels, 236, 160)[0] as i32 };
    let before = contrast(&sharp);
    let after = contrast(&frosted);
    assert!(
        before.abs() >= 80,
        "control: an unfrosted panel must keep the strip's edge, got {before}"
    );
    assert!(
        after.abs() <= before.abs() / 2,
        "a frost of 36 left {after} of the strip's {before} contrast: the body is not blurred"
    );
}
