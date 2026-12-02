// Responsibility: Liquid-glass demo: the two glass backends side by side on identical
// handles, over a canvas with a cursor orb behind the glass.

use riode::prelude::*;
use riode_primitives::props::*;
use riode_primitives::primitives::Shape;

pub const HOT_TITLE: &str = "Forcefloat — Liquid Glass";
pub const HOT_WIDTH: u32 = 1024;
pub const HOT_HEIGHT: u32 = 760;
pub const HOT_BG: u32 = 0x11131C;

const ORB_DIAMETER: f32 = 120.0;
const TILE_HEIGHT: f32 = 84.0;
const INK: u32 = 0x1A1D29;

#[component(name = "liquid_glass::Page")]
pub fn Page() -> impl IntoElement {
    // The orb's centre, in window coordinates — the same space a pointer event
    // reports. Nothing is offset here, so the orb sits under the cursor exactly;
    // an interior group would have to add its own origin back, which is what the
    // earlier canvas-anchored version got wrong.
    let orb = use_signal(Point::new(250.0, 300.0));
    let orb_move = orb;

    let ox = orb.map(|p| p.x - ORB_DIAMETER / 2.0);
    let oy = orb.map(|p| p.y - ORB_DIAMETER / 2.0);

    view! {
        <g
            w="fill"
            h="fill"
            fill={HOT_BG}
            on_pointer_move={move |e| {
                orb_move.set(e.position);
            }}
        >
            // The orb paints first, so it sits behind every tile and in front of the
            // dark background, which is exactly what a tile's backdrop snapshot
            // contains. Every row carries one handle set, identical across both
            // backends, so a difference within a row is a difference in the optical
            // model and in nothing else. The rows that are not about frost run at
            // `frost: 0`: the verbatim backend has no diffusive stage at all, so a
            // frosted body is not a like-for-like read of anything else.
            <g absolute x={ox} y={oy} w={ORB_DIAMETER} h={ORB_DIAMETER} rounded={ORB_DIAMETER / 2.0} fill=0xFF8C00 />

            <g col absolute x={0.0} y={0.0} w="fill" p={16.0} gap={10.0}>
                <g row w="fill" h={28.0} place="center">
                    <text s={20.0} weight={700} color={0xF2F4FF}>
                        "Liquid Glass — two implementations, one set of handles"
                    </text>
                </g>

                <g row w="fill" h={18.0} gap={24.0}>
                    <text s={11.0} weight={700} color={0x5A6070}>"BASELINE · figma_glass"</text>
                    <text s={11.0} weight={700} color={0x5A6070}>"VERBATIM · refract.wgsl"</text>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 0, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"refraction 60 · no frost"</text>
                        </g>
                        <g col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 0, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"the lens only"</text>
                        </g>
                    </g>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 100 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"splay 100 · split"</text>
                        </g>
                        <g col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 100 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"inert"</text>
                        </g>
                    </g>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 100, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"dispersion 100 · n ± 0.15"</text>
                        </g>
                        <g col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 100, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"inert"</text>
                        </g>
                    </g>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 20, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"frost 20 · Gaussian"</text>
                        </g>
                        <g col w="fill" h="fill" glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 20, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"no blur"</text>
                        </g>
                    </g>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" squircle={36} glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"superellipse SDF"</text>
                        </g>
                        <g col w="fill" h="fill" squircle={36} glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"n = 2 only"</text>
                        </g>
                    </g>
                </g>

                <g w="fill" h={TILE_HEIGHT}>
                    <g row absolute x={0.0} y={0.0} w="fill" h="fill" gap={24.0}>
                        <g col w="fill" h="fill" shape={Shape::corners(28.0, 0.0, 28.0, 0.0)} glass={{ backend: Baseline, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"BASELINE"</text>
                            <text s={9.0} color={INK}>"two radii · sharp corners"</text>
                        </g>
                        <g col w="fill" h="fill" shape={Shape::corners(28.0, 0.0, 28.0, 0.0)} glass={{ backend: Verbatim, angle: -45, sheen: 0.8, refraction: 60, depth: 48, dispersion: 30, frost: 0, splay: 0 }} p={10.0} gap={3.0}>
                            <text s={10.0} weight={700} color={INK}>"VERBATIM"</text>
                            <text s={9.0} color={INK}>"min radius only"</text>
                        </g>
                    </g>
                </g>
            </g>
        </g>
    }
}
