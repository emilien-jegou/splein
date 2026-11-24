use riode::prelude::*;
use riode_primitives::primitives::shadow::Shadow;
use riode_primitives::props::{fill, rounded};

pub const HOT_TITLE: &str = "Aurora — Shadow Lab";
pub const HOT_WIDTH: u32 = 1280;
pub const HOT_HEIGHT: u32 = 640;
pub const HOT_BG: u32 = 0xF1CFFC;

const INK: u32 = 0x483050;
const LABEL: f32 = 16.0;

#[component]
fn ShadowCard(label: &'static str, shadow: Shadow) -> impl IntoElement {
    view! {
        <g col gap=24 align_v="center">
            <text s={LABEL} weight=500 color={INK}>{label}</text>
            <g w=150 h=150 rounded=8 fill=0xFFFFFF underlay={shadow} />
        </g>
    }
}

#[component]
fn CircleCard(label: &'static str, shadow: Shadow) -> impl IntoElement {
    view! {
        <g col gap=24 align_v="center">
            <text s={LABEL} weight=500 color={INK}>{label}</text>
            <g w=150 h=150 rounded=75 fill=0xFFFFFF underlay={shadow} />
        </g>
    }
}

#[component(name = "shadow_lab::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" fill={HOT_BG} align_v="center" align_h="center">
            <g col w="fill" gap=24 align_v="center" align_h="center">
                <g row w="fill" gap=48 px=48 align_v="center" align_h="center">
                <ShadowCard
                    label="Typical Shadow"
                    shadow={Shadow::web_like(3.0, 6.0, 6.0, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.35))}
                />
                <ShadowCard
                    label="Optimized Shadow"
                    shadow={Shadow::layered(Color::rgba(122.0 / 255.0, 61.0 / 255.0, 143.0 / 255.0, 0.15))
                        .drops(&[(0.5, 1.0, 1.0), (1.0, 2.0, 2.0), (2.0, 4.0, 4.0), (4.0, 8.0, 8.0), (8.0, 16.0, 16.0)])}
                />
                <ShadowCard
                    label="Inset Top"
                    shadow={Shadow::web_like(0.0, 4.0, 12.0, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.3)).inset()}
                />
                <ShadowCard
                    label="Inset Ring"
                    shadow={Shadow::web_like(0.0, 0.0, 12.0, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.25)).inset()}
                />
                <CircleCard
                    label="Rounded Shape"
                    shadow={Shadow::web_like(0.0, 8.0, 16.0, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.4))}
                />
                </g>
            </g>
        </g>
    }
}
