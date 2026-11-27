// Responsibility: The demo page: a white scrolling canvas with a cursor orb behind four
// differently sized glass cards, each rendered by one upstream implementation's shader.

use riode::prelude::*;
use riode_primitives::props::*;
use riode_primitives::Fill;

use crate::content::CardTextProps;
use crate::labs::android::lab_android;
use crate::labs::kit::lab_kit;
use crate::labs::mac26::lab_mac26;
use crate::labs::mac27::lab_mac27;

pub const HOT_TITLE: &str = "Liquid glass lab - four upstream recipes, converted to WGSL";
pub const HOT_WIDTH: u32 = 1180;
pub const HOT_HEIGHT: u32 = 780;
pub const HOT_BG: u32 = 0xFFFFFF;

const INK: u32 = 0x1B1F2A;
const MUTED: u32 = 0x6B7280;
const ORB_DIAMETER: f32 = 180.0;
const ORB_FILL: u32 = 0xFF8C00;
const CONTENT_HEIGHT: f32 = 1520.0;
const GAP: f32 = 20.0;

/// The scrollbar thumb: a dark, half-transparent pill over the white page.
fn thumb_ink() -> Chain {
    Fill::solid(Color::hex_alpha(0x0A0A0A, 0.45)).into()
}

#[component(name = "liquid_glass_lab::Page")]
pub fn Page() -> impl IntoElement {
    // The orb is pinned to the window, not to the page: it paints inside the scroll content
    // so every card's backdrop snapshot contains it, and its y is compensated by the scroll
    // offset so it stays under the cursor while the page moves.
    let orb = use_signal(Point::new(360.0, 300.0));
    let orb_move = orb;
    let sc = use_scroll(0.0);

    let ox = orb.map(|p| p.x - ORB_DIAMETER / 2.0);
    let oy = orb.combine(sc.offset, |p, offset| p.y + offset - ORB_DIAMETER / 2.0);

    view! {
        <g
            w="fill"
            h="fill"
            fill={HOT_BG}
            on_pointer_move={move |e| {
                orb_move.set(e.position);
            }}
        >
            <ScrollView width="fill" height="fill" handle={sc} thumb_fill={thumb_ink()}>
                <g w="fill" h={CONTENT_HEIGHT}>
                    // Painted first, so it sits behind every card and in front of the page:
                    // exactly what a card's backdrop snapshot holds.
                    <g absolute x={ox} y={oy} w={ORB_DIAMETER} h={ORB_DIAMETER} rounded={ORB_DIAMETER / 2.0} fill={ORB_FILL} />

                    <g col absolute x={0.0} y={0.0} w="fill" p={28.0} gap={GAP}>
                        <g col w="fill" gap={6.0}>
                            <text s={22.0} weight={700} color={INK}>
                                "Four upstream liquid glasses, one page"
                            </text>
                            <text s={11.0} weight={700} color={MUTED}>
                                "SCROLL: THE ORB STAYS UNDER THE CURSOR, THE CARDS MOVE OVER IT"
                            </text>
                        </g>

                        <g row w="fill" gap={GAP}>
                            <g col w={320.0} h={200.0} rounded={28.0} lab_android=()>
                                <CardText title="ANDROIDLIQUIDGLASS" note="AGSL lens, 7-tap dispersion, additive rim" />
                            </g>
                            <g col w={260.0} h={200.0} rounded={22.0} lab_kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="Metal Snell lens, LCH Fresnel and glare" />
                            </g>
                        </g>

                        <g row w="fill" gap={GAP}>
                            <g col w={240.0} h={170.0} rounded={18.0} lab_mac26=()>
                                <CardText title="REACT NATIVE 26" note="two refraction lobes, mip blur, edge bleed" />
                            </g>
                            <g col w={340.0} h={170.0} rounded={34.0} lab_mac27=()>
                                <CardText title="REACT NATIVE 27" note="shadow first, ring, key fill, blur fill" />
                            </g>
                        </g>

                        <g row w="fill" gap={GAP}>
                            <g col w={200.0} h={150.0} rounded={24.0} lab_android=()>
                                <CardText title="ANDROIDLIQUIDGLASS" note="small" />
                            </g>
                            <g col w={200.0} h={150.0} rounded={24.0} lab_kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="small" />
                            </g>
                            <g col w={200.0} h={150.0} rounded={24.0} lab_mac26=()>
                                <CardText title="REACT NATIVE 26" note="small" />
                            </g>
                            <g col w={200.0} h={150.0} rounded={24.0} lab_mac27=()>
                                <CardText title="REACT NATIVE 27" note="small" />
                            </g>
                        </g>

                        <g row w="fill" gap={GAP}>
                            <g col w={300.0} h={180.0} rounded={40.0} lab_mac27=()>
                                <CardText title="REACT NATIVE 27" note="roundest corner" />
                            </g>
                            <g col w={180.0} h={180.0} rounded={90.0} lab_android=()>
                                <CardText title="ANDROID" note="pill" />
                            </g>
                            <g col w={220.0} h={180.0} rounded={16.0} lab_kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="shallow radius" />
                            </g>
                        </g>
                    </g>
                </g>
            </ScrollView>
        </g>
    }
}
