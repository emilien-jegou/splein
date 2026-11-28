//! A mask lab: the same tile, cut five ways.
//!
//! Every tile paints the same rectangle; only the mask differs. That is the point of the page —
//! a mask is coverage multiplying a node's alpha, so what changes between the tiles is where the
//! node exists, never what colour it is inside the area it keeps.

use riode::foundation::Mask;
use riode::prelude::*;
use riode_primitives::props::{fill, mask, rounded};
use riode_primitives::{MaskBand, MaskBox, MaskEllipse};
use std::f32::consts::FRAC_PI_3;

pub const HOT_TITLE: &str = "Aurora — Mask Lab";
pub const HOT_WIDTH: u32 = 1280;
pub const HOT_HEIGHT: u32 = 640;
pub const HOT_BG: u32 = 0xF4F1EC;

const INK: u32 = 0x2B2A28;
const MUTED: u32 = 0x76716A;
const CARD: f32 = 200.0;
const HEIGHT: f32 = 160.0;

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

/// Either area: the box, plus a band crossing it.
fn union_band_mask() -> Mask {
    Mask::new(MaskEllipse::new()).union(MaskBand::new(FRAC_PI_3, 30.0))
}

/// Only where both: an ellipse limited to a band — a slash.
fn intersect_band_mask() -> Mask {
    Mask::new(MaskEllipse::new()).intersect(MaskBand::new(FRAC_PI_3, 30.0))
}

#[component]
fn MaskCard(label: &'static str, note: &'static str, tint: u32, coverage: Mask) -> impl IntoElement {
    view! {
        <g col gap=14 align_v="center">
            <g
                w={CARD}
                h={HEIGHT}
                rounded=18
                fill={tint}
                mask={coverage}
            />
            <text s=15.0 weight=600 color={INK}>{label}</text>
            <text s=13.0 weight=400 color={MUTED}>{note}</text>
        </g>
    }
}

#[component(name = "mask_lab::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" fill={HOT_BG} align_v="center" align_h="center" gap=40>
            <g col gap=6 align_h="center">
                <text s=30.0 weight=700 color={INK}>{"Masks"}</text>
                <text s=15.0 weight=400 color={MUTED}>
                    {"One tile, five coverages: a mask multiplies alpha, so it cuts a node instead of tinting it."}
                </text>
            </g>
            <g row gap=34 align_v="start" align_h="center">
                <MaskCard label="ellipse" note="inscribed, hard edge" tint={0xE8543F} coverage={ellipse_mask()} />
                <MaskCard label="feathered" note="18 px ramp" tint={0xF0A03C} coverage={feathered_mask()} />
                <MaskCard label="subtract" note="a band cut out" tint={0x4E9E6B} coverage={cut_band_mask()} />
                <MaskCard label="union" note="box plus band" tint={0x3D7BD6} coverage={union_band_mask()} />
                <MaskCard label="intersect" note="only where both" tint={0x8A5BD6} coverage={intersect_band_mask()} />
            </g>
            <text s=13.0 weight=400 color={MUTED}>
                {"Fields: MaskEllipse / MaskBox / MaskBand, combined with union · intersect · subtract"}
            </text>
        </g>
    }
}
