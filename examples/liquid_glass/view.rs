// Responsibility: Defines the liquid-glass demo view and its window metadata.

use riode::prelude::*;
use riode_primitives::props::{fill, glass, opacity, rounded};

pub const HOT_TITLE: &str = "Forcefloat — Riode Figma Glass";
pub const HOT_WIDTH: u32 = 820;
pub const HOT_HEIGHT: u32 = 520;
pub const HOT_BG: u32 = 0x11131C;

#[component(name = "liquid_glass::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" fill={HOT_BG} p=36 gap=28 align_v="center" align_h="center">
            <g col align_v="center" gap=8>
                <text s=28 weight=700 color=0xF2F4FF>"Figma Glass"</text>
                <text s=14 color=0xAAB1C5>
                    "Glass beside a non-glass opacity effect"
                </text>
            </g>

            // High-contrast backdrop: stripes and typography make displacement,
            // chromatic separation, and frost visible to human inspection.
            <g w="fill" h=150>
                <g row w="fill" h="fill">
                    <g w="25%" h="fill" fill=0xF05A78 />
                    <g w="25%" h="fill" fill=0xF5B942 />
                    <g w="25%" h="fill" fill=0x36B7A5 />
                    <g w="25%" h="fill" fill=0x5865D8 />
                </g>
                <g row absolute x=0 y=0 w="fill" h="fill" align_h="space_between" align_v="center">
                    <g col w=220 h=150 rounded=26
                        glass={{
                            angle: -45,
                            sheen: 0.8,
                            refraction: 80,
                            depth: 20,
                            dispersion: 50,
                            frost: 4,
                            splay: 0,
                        }}
                        p=18 gap=12
                    >
                        <text s=12 weight=700 color=0xFFFFFF>"ROUNDED RECT"</text>
                        <text s=24 weight=700 color=0xFFFFFF>"Refraction"</text>
                        <text s=13 color=0xFFFFFF>"Frost 4 · Dispersion 50"</text>
                    </g>
                    <g col w=220 h=150 rounded=26 opacity=0.5 p=18 gap=12>
                        <text s=12 weight=700 color=0xFFFFFF>"OPACITY EFFECT"</text>
                        <text s=24 weight=700 color=0xFFFFFF>"Half Opacity"</text>
                        <text s=13 color=0xFFFFFF>"Different composite shader"</text>
                    </g>
                    <g col w=220 h=150 rounded=26 fill=0x344055 p=18 gap=12>
                        <text s=12 weight=700 color=0xFFFFFF>"NO EFFECT"</text>
                        <text s=24 weight=700 color=0xFFFFFF>"Plain Group"</text>
                        <text s=13 color=0xFFFFFF>"Same size and children"</text>
                    </g>
                </g>
            </g>
        </g>
    }
}
