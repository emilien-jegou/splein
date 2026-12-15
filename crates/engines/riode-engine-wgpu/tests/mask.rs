// Responsibility: Proves a mask cuts a node's alpha where the mask's coverage is zero.

//! A mask is coverage that multiplies alpha (II.10.2). Two things have to be true of it and only
//! one of them is obvious:
//!
//! - outside the mask's area the node writes nothing, so the background shows through;
//! - inside it the node writes what it would have written unmasked — a mask is a cut, not a tint,
//!   so it must not shift the colour of what survives.
//!
//! The stages combine on the coverage field, so the same probe covers union, intersection and
//! subtraction: each one is asked for a pixel it must keep and a pixel it must drop.

mod common;

use common::{full_damage, paint, pixel, renderer, BASE};
use riode_core::foundation::{LayerPaint, Mask, Point, ResolvedRect};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_primitives::{Fill, MaskBand, MaskBox, MaskEllipse};

/// A red box on the surface, masked by whatever the caller asks for.
const BOX: (f32, f32, f32, f32) = (40.0, 40.0, 160.0, 100.0);

fn scene(mask: Option<Mask>) -> Scene {
    let (x, y, w, h) = BOX;
    let rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFF0000).into()),
            mask,
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    scene
}

fn render(mask: Option<Mask>) -> Vec<u8> {
    let (mut renderer, mut readback) = renderer();
    paint(&mut renderer, &mut readback, &scene(mask), &full_damage())
}

fn background() -> [u8; 4] {
    [BASE as u8, (BASE >> 8) as u8, (BASE >> 16) as u8, 255]
}

/// A pixel that is the box's own red, or the background, within a tolerance.
fn assert_red(pixels: &[u8], at: (usize, usize), what: &str) {
    let got = pixel(pixels, at.0, at.1);
    assert!(
        got[0] > 200 && got[1] < 60 && got[2] < 60,
        "{what} at {at:?} is {got:?}, not the node's colour: a mask must cut, not tint"
    );
}

fn assert_background(pixels: &[u8], at: (usize, usize), what: &str) {
    let got = pixel(pixels, at.0, at.1);
    let expected = background();
    assert!(
        (0..3).all(|i| (i32::from(got[i]) - i32::from(expected[i])).abs() <= 2),
        "{what} at {at:?} is {got:?}, not the background {expected:?}: the mask did not cut"
    );
}

/// An unmasked node, so the mask's effect is a difference rather than a guess about the fixture.
#[test]
fn an_unmasked_node_paints_its_whole_box() {
    let whole = render(None);
    assert_red(&whole, (60, 60), "box corner");
    assert_red(&whole, (120, 90), "box centre");
}

/// An ellipse inscribes a circle: the centre survives, the corners of the box do not.
#[test]
fn an_ellipse_mask_cuts_the_boxes_corners() {
    let masked = render(Some(Mask::new(MaskEllipse::new())));
    assert_red(&masked, (120, 90), "box centre");
    assert_background(&masked, (44, 44), "box corner");
    // The cut is shape, not size: the far side of the ellipse still paints.
    // (60, 30) off the centre is inside the inscribed ellipse; the corner is not.
    assert_red(&masked, (180, 120), "ellipse quarter");
}

/// Union covers either area, intersection covers both, subtraction cuts one out of the other.
#[test]
fn the_operators_combine_on_coverage() {
    // Two bands, one horizontal and one vertical: their union is a cross, their intersection a
    // square at the centre, and the vertical cut out of the horizontal leaves two arms.
    let horizontal = || MaskBand::new(0.0, 30.0);
    let vertical = || MaskBand::new(std::f32::consts::FRAC_PI_2, 30.0);

    let union = render(Some(Mask::new(horizontal()).union(vertical())));
    assert_red(&union, (56, 90), "union: horizontal arm");
    assert_red(&union, (120, 56), "union: vertical arm");
    assert_background(&union, (56, 56), "union: off both bands");

    let intersect = render(Some(Mask::new(horizontal()).intersect(vertical())));
    assert_red(&intersect, (120, 90), "intersection: crossing");
    assert_background(&intersect, (56, 90), "intersection: horizontal arm only");
    assert_background(&intersect, (120, 56), "intersection: vertical arm only");

    let subtract = render(Some(Mask::new(horizontal()).subtract(vertical())));
    assert_red(&subtract, (56, 90), "subtraction: left arm");
    assert_red(&subtract, (184, 90), "subtraction: right arm");
    assert_background(&subtract, (120, 90), "subtraction: the cut");
}

/// A feathered edge is a ramp, and the ramp is continuous: no ring of background inside it.
#[test]
fn a_feathered_mask_steps_down_instead_of_vanishing() {
    let masked = render(Some(Mask::new(MaskBox::new(0.0).feather(14.0))));
    let (x, _, _, h) = BOX;
    let row = (BOX.1 + h * 0.5) as usize;
    // Walk inward from the box's left edge: the coverage must rise monotonically.
    let mut previous = 0i32;
    let mut steps = 0;
    for offset in 0..18 {
        let at = (x as usize + offset, row);
        let red = i32::from(pixel(&masked, at.0, at.1)[0]);
        assert!(
            red >= previous - 1,
            "the feather is not monotone at {at:?}: {red} after {previous}"
        );
        if red != previous {
            steps += 1;
        }
        previous = red;
    }
    assert!(
        steps >= 6,
        "a 14 px feather produced only {steps} distinct steps across 18 px: the ramp is a step"
    );
}

/// Three tiles of one frame with the same passes and different masks.
///
/// The module a group draws is *composed from its paint*, and a mask is part of that module —
/// its stages are emitted as code, and each operator decides the line that combines it. So the
/// composition cache is keyed on the mask as well as on the passes. It was not, and the first
/// composition built then served every tile of the frame: three cards painted with one card's
/// cut, each writing its own uniforms into a module built for another shape. One tile per probe
/// could never catch it — the bug needs a *second* paint to reuse the first one's module.
#[test]
fn tiles_with_the_same_passes_do_not_share_a_composition() {
    let tiles: [(f32, Option<Mask>); 3] = [
        (10.0, None),
        (120.0, Some(Mask::new(MaskEllipse::new()))),
        (230.0, Some(Mask::new(MaskBand::new(0.0, 12.0)))),
    ];
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    for (x, mask) in tiles {
        let rect = ResolvedRect::builder()
            .x(x)
            .y(70.0)
            .width(80.0)
            .height(60.0)
            .build();
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: LayerPaint {
                surface: Some(Fill::solid(0xFF0000).into()),
                mask,
                ..LayerPaint::default()
            },
        });
    }
    scene.push_chunk(chunk);
    let (mut renderer, mut readback) = renderer();
    let pixels = paint(&mut renderer, &mut readback, &scene, &full_damage());

    // Unmasked: its corner is the box's own colour, so nothing was inherited from a neighbour.
    assert_red(&pixels, (12, 72), "unmasked tile corner");
    // Ellipse: the same corner is cut, and its centre survives.
    assert_background(&pixels, (122, 72), "ellipse tile corner");
    assert_red(&pixels, (160, 100), "ellipse tile centre");
    // Band: a horizontal stripe, so the centre line paints and the top edge does not.
    assert_red(&pixels, (270, 100), "band tile stripe");
    assert_background(&pixels, (270, 74), "band tile above the stripe");
}

/// A mask on a composited node cuts the *composite*, not the surface under it.
///
/// A mask belongs to exactly one phase, and the paint's own shape picks it: a bundle with a
/// composite chain is cut at its composite, so the cut applies to everything the layer produced.
/// That is what makes `mask={…}` compose with an effect — a glass card, a shadow, an opacity —
/// instead of cutting the fill and then having the effect paint over the cut.
///
/// The fixture makes the two orders distinguishable: the surface writes red and the composite
/// writes green over the whole box. Cutting the surface would leave the corner green (the
/// composite has no cut); cutting the composite leaves it background, which is what a mask on a
/// glass card must do.
#[test]
fn a_mask_cuts_the_composite_not_the_surface_under_it() {
    let (x, y, w, h) = BOX;
    let rect = ResolvedRect::builder().x(x).y(y).width(w).height(h).build();
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    // The layer's content is red; its composite chain writes green over the whole box, and the
    // mask hangs off that same bundle.
    chunk.push(SceneCommand::BeginLayer {
        id: riode_core::scene::command::LayerId(1),
        rect,
        extent: rect,
        paint: LayerPaint {
            composite: Some(riode_core::foundation::Chain::from_boxes(vec![Box::new(
                Fill::solid(0x00FF00),
            )])),
            mask: Some(Mask::new(MaskEllipse::new())),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(0xFF0000).into()),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer {
        id: riode_core::scene::command::LayerId(1),
    });
    scene.push_chunk(chunk);
    let (mut renderer, mut readback) = renderer();
    let pixels = paint(&mut renderer, &mut readback, &scene, &full_damage());

    let centre = pixel(&pixels, (x + w * 0.5) as usize, (y + h * 0.5) as usize);
    assert!(
        centre[1] > 100,
        "the centre is {centre:?}: the composite chain's green must survive the mask, or the \
         cut landed under it"
    );
    assert_background(&pixels, (44, 44), "a composited node's cut corner");
}
