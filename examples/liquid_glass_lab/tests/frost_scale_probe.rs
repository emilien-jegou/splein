// Responsibility: What the baseline frost delivers per raster scale: a Gaussian of the radius
// it asks for, smooth on a curved edge, with no seam anywhere in the panel body.

use riode::foundation::{Chain, Color, LayerPaint, Pass, Point, ResolvedRect};
use riode::paint::{Fill, Glass};
use riode::render::DamageRegion;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

/// The demo's surface, logical px.
const SURFACE: (f32, f32) = (1024.0, 760.0);
/// The orb behind the card, logical px: a disc, so its blurred edge is curved.
const ORB: (f32, f32, f32) = (250.0, 300.0, 120.0);
/// The `frost 20` tile of `examples/liquid_glass`, logical px.
const CARD: (f32, f32, f32, f32) = (16.0, 250.0, 484.0, 84.0);
const FROST: f32 = 20.0;

fn full_damage(w: u32, h: u32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(w as f32)
            .height(h as f32)
            .build(),
    );
    damage
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
    ResolvedRect::builder().x(x).y(y).width(w).height(h).build()
}

/// The demo's tile over the orb, its handles taken from `examples/liquid_glass/view.rs`.
fn scene(frost: f32, orb: bool, splay: f32) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(rect(0.0, 0.0, SURFACE.0, SURFACE.1), Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: rect(0.0, 0.0, SURFACE.0, SURFACE.1),
        extent: rect(0.0, 0.0, SURFACE.0, SURFACE.1),
        paint: LayerPaint {
            surface: Some(Fill::solid(0x11131C).into()),
            ..LayerPaint::default()
        },
    });
    if orb {
        let mut paint = LayerPaint {
            surface: Some(Fill::solid(0xFF8C00).into()),
            ..LayerPaint::default()
        };
        paint.shape = Some(riode::paint::Shape::rounded(ORB.2 * 0.5));
        chunk.push(SceneCommand::DrawSurface {
            rect: rect(ORB.0 - ORB.2 * 0.5, ORB.1 - ORB.2 * 0.5, ORB.2, ORB.2),
            extent: rect(ORB.0 - ORB.2 * 0.5, ORB.1 - ORB.2 * 0.5, ORB.2, ORB.2),
            paint,
        });
    }
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: rect(CARD.0, CARD.1, CARD.2, CARD.3),
        extent: rect(CARD.0, CARD.1, CARD.2, CARD.3),
        paint: LayerPaint {
            composite: Some(Chain::from_boxes(vec![Box::new(
                Glass::builder()
                    .light_angle(-45.0)
                    .light_intensity(0.8)
                    .refraction(60.0)
                    .depth(48.0)
                    .dispersion(30.0)
                    .frost(frost)
                    .splay(splay)
                    .build(),
            ) as Box<dyn Pass>])),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect: rect(CARD.0, CARD.1, CARD.2, CARD.3),
        extent: rect(CARD.0, CARD.1, CARD.2, CARD.3),
        paint: LayerPaint {
            surface: Some(Fill::solid(Color::hex_alpha(0xFFFFFF, 0.0)).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

/// Renders at raster scale `d`; scene rects are logical, the renderer applies the density.
fn render(frost: f32, orb: bool, d: f32) -> (Vec<u8>, usize) {
    let (w, h) = ((SURFACE.0 * d) as u32, (SURFACE.1 * d) as u32);
    let pixels = pollster::block_on(async {
        let gpu = WgpuContext::init_headless(w, h)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer.set_scale(d);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(
                &scene(frost, orb, 0.0),
                Color::hex(0x11131C),
                &full_damage(w, h),
            )
            .expect("render");
        readback.readback_rgba8(&renderer.gpu()).expect("readback")
    });
    (pixels, w as usize)
}

fn px(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let s = &pixels[(y * width + x) * 4..][..4];
    [s[0], s[1], s[2], s[3]]
}

/// The card's body, device px, clear of the 20 px rim band that is meant to have structure.
fn body(d: f32) -> (usize, usize, usize, usize) {
    let inset = (20.0 * d) as usize;
    (
        (CARD.0 * d) as usize + inset,
        ((CARD.0 + CARD.2) * d) as usize - inset,
        (CARD.1 * d) as usize + inset,
        ((CARD.1 + CARD.3) * d) as usize - inset,
    )
}

/// Max `|p - mean(4-neighbours)|`, and where it is.
///
/// This is the metric a grid shows up in. A smooth blur's surface is locally flat: a Gaussian
/// of any radius keeps this to the 8-bit rounding of its own gradient. A single bilinear tap of
/// a coarse level reconstructs the level piecewise linearly, so on a *curved* edge the arc
/// carries a ripple with the level's period -- invisible on the vertical step that an
/// axis-aligned probe uses, and exactly what "a grid of a few pixels" is.
fn laplacian(pixels: &[u8], width: usize, d: f32) -> (i32, usize, usize) {
    let (x0, x1, y0, y1) = body(d);
    let at = |x: usize, y: usize| px(pixels, width, x, y)[0] as f32;
    let mut worst = (0i32, 0usize, 0usize);
    for y in (y0 + 1)..(y1 - 1) {
        for x in (x0 + 1)..(x1 - 1) {
            let ring = (at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1)) / 4.0;
            let value = (at(x, y) - ring).abs().round() as i32;
            if value > worst.0 {
                worst = (value, x, y);
            }
        }
    }
    worst
}

/// The frost must be smooth at every raster scale, on the demo's own tile.
#[test]
fn the_frost_is_smooth_on_a_curved_edge_at_every_scale() {
    for d in [1.0, 2.0, 3.0] {
        let sharp = render(0.0, true, d);
        let frosted = render(FROST, true, d);
        let (value, x, y) = laplacian(&frosted.0, frosted.1, d);
        let (control, ..) = laplacian(&sharp.0, sharp.1, d);
        println!("density {d}: frost {value} at ({x}, {y}), sharp {control}");
        assert!(
            control > 8,
            "density {d}: the unfrosted card has a {control}-code Laplacian, so this probe is \
             not looking at a blurred edge at all"
        );
        assert!(
            value <= 8,
            "density {d}: the frosted body carries a {value}-code Laplacian at ({x}, {y}) \
             against {control} unfrosted: the panel is a grid, not a blur"
        );
    }
}

/// The radius the frost delivers must be the one it asks for.
///
/// `frost * 0.35` logical px of Gaussian is the reference's `ImageFilter.blur` radius, and
/// `blur_lod` picks the level by that sigma. A Gaussian's 10-90 % width is `2.563 sigma`, so
/// the width of the orb's blurred arc is the measurement. The tolerance is wide because the
/// shader blurs in linear light while the readback is encoded: that reads 10-25 % narrower in
/// the 8-bit frame.
#[test]
fn the_frost_delivers_the_radius_it_asks_for() {
    for d in [1.0, 2.0] {
        let frosted = render(FROST, true, d);
        let width = frosted.1;
        let y = (ORB.1 * d) as usize;
        let (x0, x1, ..) = body(d);
        let profile: Vec<f32> = (x0..x1)
            .map(|x| px(&frosted.0, width, x, y)[0] as f32)
            .collect();
        let low = profile.iter().copied().fold(255.0, f32::min);
        let high = profile.iter().copied().fold(0.0, f32::max);
        let measured = ramp_width(&profile, low, high).unwrap_or(0.0);
        let sigma = FROST * 0.35 * d;
        let expected = 2.563 * sigma;
        println!("density {d}: 10-90 width {measured:.1} px, sigma {sigma:.1} wants {expected:.1}");
        assert!(
            measured >= expected * 0.6 && measured <= expected * 1.6,
            "density {d}: the frost delivered a {measured:.1} px 10-90 width for a {sigma:.1} px \
             sigma, which wants {expected:.1}"
        );
    }
}

/// The width of the first rising edge, from 10 % to 90 % of the profile's own range.
fn ramp_width(profile: &[f32], low: f32, high: f32) -> Option<f32> {
    let ten = low + (high - low) * 0.1;
    let ninety = low + (high - low) * 0.9;
    let start =
        (1..profile.len()).find(|index| profile[index - 1] <= ten && profile[*index] > ten)?;
    let end = (start..profile.len()).find(|index| profile[*index] >= ninety)?;
    Some((end - start) as f32)
}

/// The card's whole box, two pixels in from the readback's own edge.
fn whole(d: f32) -> (usize, usize, usize, usize) {
    (
        (CARD.0 * d) as usize + 2,
        ((CARD.0 + CARD.2) * d) as usize - 2,
        (CARD.1 * d) as usize + 2,
        ((CARD.1 + CARD.3) * d) as usize - 2,
    )
}

/// The same Laplacian, over the whole card: rim band included, which is where the warp lives.
fn whole_card(pixels: &[u8], width: usize, d: f32) -> (i32, usize, usize) {
    let (x0, x1, y0, y1) = whole(d);
    let at = |x: usize, y: usize| px(pixels, width, x, y)[0] as f32;
    let mut worst = (0i32, 0usize, 0usize);
    for y in (y0 + 1)..(y1 - 1) {
        for x in (x0 + 1)..(x1 - 1) {
            let ring = (at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1)) / 4.0;
            let value = (at(x, y) - ring).abs().round() as i32;
            if value > worst.0 {
                worst = (value, x, y);
            }
        }
    }
    worst
}

/// A card whose lens warps hard enough to make its footprint an ellipse.
///
/// The refraction compresses along the silhouette's normal; the splay stretches along its
/// tangent, by `splay` of the band's span. At 60 % both extents are far from one, and the
/// elliptical sampler's tap path is engaged over most of the band.
const SPLAY: f32 = 60.0;

fn render_warped(d: f32) -> (Vec<u8>, usize) {
    let (w, h) = ((SURFACE.0 * d) as u32, (SURFACE.1 * d) as u32);
    let pixels = pollster::block_on(async {
        let gpu = WgpuContext::init_headless(w, h)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer.set_scale(d);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(
                &scene(FROST, true, SPLAY),
                Color::hex(0x11131C),
                &full_damage(w, h),
            )
            .expect("render");
        readback.readback_rgba8(&renderer.gpu()).expect("readback")
    });
    (pixels, w as usize)
}

/// The warp must stay one continuous image, at every raster scale.
///
/// II.7.2's sampler switches to its elliptical tap path once the footprint's major extent
/// exceeds the minor by a quarter. A branch in a shader is where a seam is born: a
/// discontinuity at the threshold reads as a hairline arc across the rim, which no probe that
/// only looks at the flat body would ever see. So this measures the same Laplacian over the
/// *whole* card, band included, where the compression is.
///
/// The bound is generous on purpose: the rim carries real structure -- a bevel ramp and a
/// stroke -- and a few codes of it is the effect, not the sampling. A seam is a step of the
/// full unfrosted contrast, which is what the control in the frost test measures at over 100.
#[test]
fn the_warped_footprint_carries_no_seam_at_every_scale() {
    // Non-vacuity: the splay has to change the band, or this measures a lens that is not
    // warping and would pass with the sampler deleted.
    let still = render(FROST, true, 1.0);
    let warped = render_warped(1.0);
    let moved = still
        .0
        .iter()
        .zip(&warped.0)
        .filter(|(a, b)| a.abs_diff(**b) > 8)
        .count();
    println!("splay {SPLAY} moved {moved} channel bytes");
    assert!(
        moved > 200,
        "the splay moved {moved} channel bytes, so this probe is not looking at a warped \
         footprint at all"
    );
    for d in [1.0, 2.0] {
        let warped = render_warped(d);
        let (value, x, y) = whole_card(&warped.0, warped.1, d);
        println!("density {d}: warped card Laplacian {value} at ({x}, {y})");
        assert!(
            value <= SEAM,
            "density {d}: the warped footprint steps by {value} codes at ({x}, {y}), against a \
             bound of {SEAM}: the elliptical sampler has a seam at its own threshold"
        );
    }
}

/// The most a frosted, warped card may step between neighbours: its flat body measures 3 to 4
/// codes, and an unfrosted edge 90, so this sits an order of magnitude above the blur and well
/// under the step a seam between two sampling strategies would leave.
const SEAM: i32 = 16;
