// Responsibility: Liquid-glass demo: the two glass backends side by side on identical
// handles, over a canvas with a cursor label behind the glass.

use riode::prelude::*;
use riode::paint::props::*;
use riode::paint::Shape;

pub const HOT_TITLE: &str = "Forcefloat — Liquid Glass";
pub const HOT_WIDTH: u32 = 1024;
pub const HOT_HEIGHT: u32 = 760;
pub const HOT_BG: u32 = 0x11131C;

/// The box the cursor label is centred in. A box rather than the label's own extent: the
/// pointer places one rect, so the text stays centred on the cursor whatever it says.
const CURSOR_BOX: f32 = 120.0;
const TILE_HEIGHT: f32 = 84.0;
const INK: u32 = 0x1A1D29;

/// The label the glass bends, at the cursor.
///
/// It paints first, so it sits behind every tile and in front of the dark background — which is
/// exactly what a tile's backdrop snapshot contains: a high-contrast edge for the lens to bend. Every
/// row carries one handle set, identical across both backends, so a difference within a row is a
/// difference in the optical model and in nothing else. The rows that are not about frost run at
/// `frost: 0`: the verbatim backend has no diffusive stage at all, so a frosted body is not a
/// like-for-like read of anything else.
///
/// The `<g>` places and the `<col>` centres: only a `<g>` takes `absolute x/y`, and only a flow tag
/// centres its child.
fn cursor_label(
    x: impl IntoProp<Length> + 'static,
    y: impl IntoProp<Length> + 'static,
) -> impl IntoElement {
    view! {
        <g absolute x=x y=y w=CURSOR_BOX h=CURSOR_BOX>
            <col w="fill" h="fill" place="center">
                <text fs=28.0 fw=700 color={0xFF8C00}>{"glass"}</text>
            </col>
        </g>
    }
}

#[component(name = "liquid_glass::Page")]
pub fn Page() -> impl IntoElement {
    // The label's centre, in window coordinates — the same space a pointer event
    // reports. Nothing is offset here, so the label sits under the cursor exactly;
    // an interior group would have to add its own origin back, which is what the
    // earlier canvas-anchored version got wrong.
    let cursor = use_signal(Point::new(250.0, 300.0));
    let cursor_move = cursor;

    let ox = cursor.map(|p| p.x - CURSOR_BOX / 2.0);
    let oy = cursor.map(|p| p.y - CURSOR_BOX / 2.0);

    view! {
        <g
            w="fill"
            h="fill"
            fill=HOT_BG
            on:pointer-move={move |e| {
                cursor_move.set(e.position);
            }}
        >
            {cursor_label(ox, oy)}

            <col absolute x=0.0 y=0.0 w="fill" p=16.0 gap=10.0>
                <row w="fill" h=28.0 place="center">
                    <text fs=20.0 fw=700 color={0xF2F4FF}>
                        "Liquid Glass — two implementations, one set of handles"
                    </text>
                </row>

                <row w="fill" h=18.0 gap=24.0>
                    <text fs=11.0 fw=700 color={0x5A6070}>"BASELINE · figma_glass"</text>
                    <text fs=11.0 fw=700 color={0x5A6070}>"VERBATIM · refract.wgsl"</text>
                </row>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 0, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"refraction 60 · no frost"</text>
                        </col>
                        <col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 0, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"the lens only"</text>
                        </col>
                    </row>
                </g>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 100 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"splay 100 · split"</text>
                        </col>
                        <col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 100 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"inert"</text>
                        </col>
                    </row>
                </g>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 100, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"dispersion 100 · n ± 0.15"</text>
                        </col>
                        <col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 100, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"inert"</text>
                        </col>
                    </row>
                </g>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 20, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"frost 20 · Gaussian"</text>
                        </col>
                        <col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 20, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"no blur"</text>
                        </col>
                    </row>
                </g>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" squircle=36 glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"superellipse SDF"</text>
                        </col>
                        <col w="fill" h="fill" squircle=36 glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"n = 2 only"</text>
                        </col>
                    </row>
                </g>

                <g w="fill" h=TILE_HEIGHT>
                    <row absolute x=0.0 y=0.0 w="fill" h="fill" gap=24.0>
                        <col w="fill" h="fill" shape={Shape::corners(28.0, 0.0, 28.0, 0.0)} glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"BASELINE"</text>
                            <text fs=9.0 color=INK>"two radii · sharp corners"</text>
                        </col>
                        <col w="fill" h="fill" shape={Shape::corners(28.0, 0.0, 28.0, 0.0)} glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p=10.0 gap=3.0>
                            <text fs=10.0 fw=700 color=INK>"VERBATIM"</text>
                            <text fs=9.0 color=INK>"min radius only"</text>
                        </col>
                    </row>
                </g>
            </col>
        </g>
    }
}
