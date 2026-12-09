// Responsibility: The demo page: a white scrolling canvas with a cursor label behind six
// differently sized glass cards, each rendered by one upstream implementation's shader, and a
// bar with Apple's variable blur on it.

use riode::prelude::*;
use riode::paint::props::*;
use riode::paint::Fill;

use crate::content::*;
use crate::labs::android::lab_android;
use crate::labs::glassen::{glassen, lab_glassen};
use crate::labs::kit::lab_kit;
use crate::labs::mac26::lab_mac26;
use crate::labs::mac27::lab_mac27;
use crate::labs::scroll_edge::lab_scroll_edge;

pub const HOT_TITLE: &str = "Liquid glass lab - six upstream recipes, converted to WGSL";
pub const HOT_WIDTH: u32 = 1180;
pub const HOT_HEIGHT: u32 = 780;
pub const HOT_BG: u32 = 0xFFFFFF;

const INK: u32 = 0x1B1F2A;
const MUTED: u32 = 0x6B7280;
/// The box the cursor label is centred in. A box rather than the label's own extent: the pointer
/// places one rect, so the text stays centred on the cursor whatever it says.
const CURSOR_BOX: f32 = 180.0;
const CONTENT_HEIGHT: f32 = 1520.0;
const GAP: f32 = 20.0;

/// The scrollbar thumb: a dark, half-transparent pill over the white page.
fn thumb_ink() -> Chain {
    Fill::solid(Color::hex_alpha(0x0A0A0A, 0.45)).into()
}

#[component(name = "liquid_glass_lab::Page")]
pub fn Page() -> impl IntoElement {
    // The label is pinned to the window, not to the page: it paints inside the scroll content
    // so every card's backdrop snapshot contains it, and its y is compensated by the scroll
    // offset so it stays under the cursor while the page moves.
    let cursor = use_signal(Point::new(360.0, 300.0));
    let cursor_move = cursor;
    let sc = use_scroll(0.0);

    let ox = cursor.map(|p| p.x - CURSOR_BOX / 2.0);
    let oy = cursor.combine(sc.offset(), |p, offset| p.y + offset - CURSOR_BOX / 2.0);

    view! {
        <g
            w="fill"
            h="fill"
            fill=HOT_BG
            on:pointer-move={move |e| {
                cursor_move.set(e.position);
            }}
        >
            <ScrollView w="fill" h="fill" handle=sc thumb_fill={thumb_ink()}>
                <g w="fill" h=CONTENT_HEIGHT>
                    // Painted first, so it sits behind every card and in front of the page:
                    // exactly what a card's backdrop snapshot holds, and a word gives a lens
                    // more edges to bend than a disc.
                    // Two boxes, two jobs: the `<g>` carries the placement — the one tag that
                    // takes `absolute x/y` and the one the disc used — and the `<col>` centres
                    // its child. A `<g>` refuses `place`, and a flow tag does not place itself.
                    <g absolute x=ox y=oy w=CURSOR_BOX h=CURSOR_BOX>
                        <col w="fill" h="fill" place="center">
                            <text fs=28.0 fw=700 color=INK>{"glass"}</text>
                        </col>
                    </g>

                    <col absolute x=0.0 y=0.0 w="fill" p=28.0 gap=GAP>
                        <col w="fill" gap=6.0>
                            <text fs=22.0 fw=700 color=INK>
                                "Six upstream liquid stages, one page"
                            </text>
                            <text fs=11.0 fw=700 color=MUTED>
                                "SCROLL: THE LABEL STAYS UNDER THE CURSOR, THE CARDS MOVE OVER IT"
                            </text>
                        </col>

                        <row w="fill" gap=GAP>
                            <col w=320.0 h=200.0 rounded=28.0 lab-android=()>
                                <CardText title="ANDROIDLIQUIDGLASS" note="AGSL lens, 7-tap dispersion, additive rim" />
                            </col>
                            <col w=260.0 h=200.0 rounded=22.0 lab-kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="Metal Snell lens, LCH Fresnel and glare" />
                            </col>
                            <col
                                w=280.0
                                h=200.0
                                rounded=26.0
                                glassen=(
                                    (0.0, 2000.0, -0.785398, 0.0),
                                    (1.0, 1.0, 1.0, 100.0),
                                    (12.0, 0.12, 180.0, 12.5),
                                    (0.12, 0.05, 0.08, 0.4),
                                    (0.008, 0.0, 1.0, 0.0)
                                )>
                                <CardText title="GLASSEN" note="elastic orb, 7-tap spectrum, ring shadow" />
                            </col>
                        </row>

                        <row w="fill" gap=GAP>
                            <col w=240.0 h=170.0 rounded=18.0 lab-mac26=()>
                                <CardText title="REACT NATIVE 26" note="two refraction lobes, mip blur, edge bleed" />
                            </col>
                            <col w=340.0 h=170.0 rounded=34.0 lab-mac27=()>
                                <CardText title="REACT NATIVE 27" note="shadow first, ring, key fill, blur fill" />
                            </col>
                        </row>

                        <row w="fill" gap=GAP>
                            <col w=200.0 h=150.0 rounded=24.0 lab-android=()>
                                <CardText title="ANDROIDLIQUIDGLASS" note="small" />
                            </col>
                            <col w=200.0 h=150.0 rounded=24.0 lab-kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="small" />
                            </col>
                            <col w=200.0 h=150.0 rounded=24.0 lab-mac26=()>
                                <CardText title="REACT NATIVE 26" note="small" />
                            </col>
                            <col w=200.0 h=150.0 rounded=24.0 lab-mac27=()>
                                <CardText title="REACT NATIVE 27" note="small" />
                            </col>
                            <col w=200.0 h=150.0 rounded=24.0 lab-glassen=()>
                                <CardText title="GLASSEN" note="small" />
                            </col>
                        </row>

                        <col w="fill" h=110.0 rounded=0.0 lab-scroll-edge=()>
                            <CardText title="SCROLL EDGE" note="Apple's variable blur, ramped over 140 px" />
                        </col>

                        <row w="fill" gap=GAP>
                            <col w=300.0 h=180.0 rounded=40.0 lab-mac27=()>
                                <CardText title="REACT NATIVE 27" note="roundest corner" />
                            </col>
                            <col w=180.0 h=180.0 rounded=90.0 lab-android=()>
                                <CardText title="ANDROID" note="pill" />
                            </col>
                            <col w=220.0 h=180.0 rounded=16.0 lab-kit=()>
                                <CardText title="LIQUIDGLASSKIT" note="shallow radius" />
                            </col>
                            <col w=320.0 h=180.0 rounded=70.0 lab-glassen=()>
                                <CardText title="GLASSEN" note="large orb" />
                            </col>
                        </row>
                    </col>
                </g>
            </ScrollView>
        </g>
    }
}
