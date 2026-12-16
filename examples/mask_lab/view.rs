//! A mask lab: the same tile, cut ten ways.
//!
//! Every tile paints the same rectangle; only the mask differs. That is the point of the page —
//! a mask is coverage multiplying a node's alpha, so what changes between the tiles is where the
//! node exists, never what colour it is inside the area it keeps.
//!
//! Row one is the three primitive bodies and the three combinators. Row two is what a canvas needed
//! beyond them: a polygon with any corner count, a pen along a subdivided curve, an inset box whose
//! body is a fraction of the node's, and the container form — the mask that cuts children instead of
//! the node's own surface.

use riode::foundation::Mask;
use riode::prelude::*;
use riode::paint::props::{fill, mask, rounded};
use riode::paint::{MaskBand, MaskBox, MaskDots, MaskEllipse, MaskInset, MaskPolygon, MaskStroke};
use std::f32::consts::FRAC_PI_3;

pub const HOT_TITLE: &str = "Aurora — Mask Lab";
pub const HOT_WIDTH: u32 = 1280;
pub const HOT_HEIGHT: u32 = 640;
pub const HOT_BG: u32 = 0xF4F1EC;

const INK: u32 = 0x2B2A28;
const MUTED: u32 = 0x76716A;
const CARD: f32 = 180.0;
const HEIGHT: f32 = 140.0;

/// The star both the polygon tile and the container tile are cut by, in percent of the box.
///
/// Spelled once so the two tiles are provably the same coverage: the tile shows what a polygon is,
/// the pair shows that the same coverage cuts a surface or a layer depending on what it is put on.
const STAR: [(f32, f32); 10] = [
    (50.0, 0.0),
    (64.0, 35.0),
    (100.0, 38.0),
    (72.0, 62.0),
    (80.0, 100.0),
    (50.0, 78.0),
    (20.0, 100.0),
    (28.0, 62.0),
    (0.0, 38.0),
    (36.0, 35.0),
];

/// A hard ellipse: the corners of the tile are simply not there.
fn ellipse_mask() -> Mask {
    Mask::new(MaskEllipse::new())
}

/// The same ellipse with a 18 px ramp instead of an edge.
fn feathered_mask() -> Mask {
    Mask::new(MaskEllipse::new().feather(18.0))
}

/// A rounded box with a diagonal band cut out of it.
fn cut_band_mask() -> Mask {
    Mask::new(MaskBox::new(26.0)).subtract(MaskBand::new(FRAC_PI_3, 34.0).feather(1.0))
}

/// Either area: the ellipse, plus a band crossing it.
fn union_band_mask() -> Mask {
    Mask::new(MaskEllipse::new()).union(MaskBand::new(FRAC_PI_3, 30.0))
}

/// Only where both: an ellipse limited to a band — a slash.
fn intersect_band_mask() -> Mask {
    Mask::new(MaskEllipse::new()).intersect(MaskBand::new(FRAC_PI_3, 30.0))
}

/// Ten corners, joined in order and closed back to the first: a star.
fn star_mask() -> Mask {
    Mask::new(MaskPolygon::new(STAR))
}

/// A pen along the bowed curve — the one coverage on the page that is not an area.
///
/// A stroke is the distance to a *segment*, so the pen is round at its caps and joins without a
/// second body, and a curve is a polyline the caller subdivides because the subdivision is a fact
/// about what is drawn rather than about the pen. `M 0 100 C 0 26 100 74 100 0` sampled at 23
/// segments puts the chord error a thousandth of the box inside the coverage ramp.
fn stroke_mask() -> Mask {
    const STEPS: usize = 23;
    let controls = [(0.0, 100.0), (0.0, 26.0), (100.0, 74.0), (100.0, 0.0)];
    let points = (0..=STEPS).map(|step| {
        let t = step as f32 / STEPS as f32;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        let x = a * controls[0].0 + b * controls[1].0 + c * controls[2].0 + d * controls[3].0;
        let y = a * controls[0].1 + b * controls[1].1 + c * controls[2].1 + d * controls[3].1;
        (x, y)
    });
    Mask::new(MaskStroke::new(3.0, points))
}

/// A body that stops 18% above the box's bottom, and a tail hanging from where it stopped.
///
/// Two shapes rather than one: an inset box is *its own rect* inside the node's, and the tail is a
/// triangle beside it. A silhouette is allowed to be the union of the two, which is what a speech
/// bubble is.
fn bubble_mask() -> Mask {
    Mask::new(MaskInset::new([0.0, 0.0, 18.0, 0.0]).radius(15.0))
        .union(MaskPolygon::new([(50.0, 82.0), (24.0, 100.0), (24.0, 82.0)]))
}

/// A lattice: the one coverage on the page made of screen distances rather than fractions of the box.
///
/// A pitch and a dot radius are what a camera projects, so they are logical px and a `%` is refused by
/// name; the phase is where the lattice's origin sits, relative to the box's centre. The board's own
/// grid is this term with both of those numbers coming from its camera.
fn lattice_mask() -> Mask {
    Mask::new(MaskDots::new(9.0, 1.6).offset(4.5, 4.5))
}

/// One tile: a masked surface, its label, and the spelling behind it.
#[component]
fn MaskCard(label: &'static str, note: &'static str, tint: u32, coverage: Mask) -> impl IntoElement {
    view! {
        <col gap=12 items="center">
            <g
                w=CARD
                h=HEIGHT
                rounded=18
                fill=tint
                mask=coverage
            />
            <text fs=14.0 fw=600 color=INK>{label}</text>
            <text fs=12.0 fw=400 color=MUTED>{note}</text>
        </col>
    }
}

/// The container form: the mask cuts the layer, so every child in it is cut.
///
/// The same star as `star_mask`, deliberately. On a `<g>` with no children the coverage multiplies
/// the node's own surface; on one that *has* children the node has to isolate first, and the cut
/// lands on the composite — which is why the letterforms below are clipped by the star's edge rather
/// than tinted by it.
#[component]
fn CutChildren(tint: u32) -> impl IntoElement {
    view! {
        <col gap=12 items="center">
            <g
                w=CARD
                h=HEIGHT
                mask="polygon(50 0, 64 35, 100 38, 72 62, 80 100, 50 78, 20 100, 28 62, 0 38, 36 35)"
            >
                <col w="fill" h="fill" gap=6 items="center" justify="center" fill=tint>
                    <text fs=15.0 fw=700 color=0xFFFFFF>{"inside"}</text>
                    <text fs=12.0 fw=400 color=0xFFFFFF>{"two children"}</text>
                </col>
            </g>
            <text fs=14.0 fw=600 color=INK>{"container"}</text>
            <text fs=12.0 fw=400 color=MUTED>{"the mask cuts children"}</text>
        </col>
    }
}

#[component(name = "mask_lab::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <col w="fill" h="fill" fill=HOT_BG items="center" justify="center" gap=34>
            <col gap=6 justify="center">
                <text fs=30.0 fw=700 color=INK>{"Masks"}</text>
                <text fs=15.0 fw=400 color=MUTED>
                    {"One tile, ten coverages: a mask multiplies alpha, so it cuts a node instead of tinting it."}
                </text>
            </col>
            <row gap=30 items="start" justify="center">
                <MaskCard label="ellipse" note="inscribed, hard edge" tint=0xE8543F coverage=ellipse_mask() />
                <MaskCard label="feathered" note="18 px ramp" tint=0xF0A03C coverage=feathered_mask() />
                <MaskCard label="subtract" note="a band cut out" tint=0x4E9E6B coverage=cut_band_mask() />
                <MaskCard label="union" note="ellipse plus band" tint=0x3D7BD6 coverage=union_band_mask() />
                <MaskCard label="intersect" note="only where both" tint=0x8A5BD6 coverage=intersect_band_mask() />
            </row>
            <row gap=30 items="start" justify="center">
                <MaskCard label="polygon" note="ten corners, percent of the box" tint=0x1F9E9E coverage=star_mask() />
                <MaskCard label="stroke" note="a pen along a subdivided cubic" tint=0xC9432B coverage=stroke_mask() />
                <MaskCard label="inset" note="a body inside its own box, plus a tail" tint=0x2F6F4F coverage=bubble_mask() />
                <MaskCard label="dots" note="a lattice, in screen px" tint=0x5A5F6E coverage=lattice_mask() />
                <CutChildren tint=0xB07A2A />
            </row>
            <text fs=12.0 fw=400 color=MUTED>
                {"Bodies: MaskBox(30%) · MaskEllipse · MaskBand · MaskPolygon(…) · MaskStroke(width, …) · MaskInset(…) · MaskDots(pitch, radius) — combined with union · intersect · subtract"}
            </text>
        </col>
    }
}
