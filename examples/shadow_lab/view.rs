use riode::paint::props::{fill, rounded, shadow};
use riode::paint::Shadow;
use riode::prelude::*;

pub const HOT_TITLE: &str = "Aurora — Shadow Lab";
pub const HOT_WIDTH: u32 = 1280;
pub const HOT_HEIGHT: u32 = 640;
pub const HOT_BG: u32 = 0xF1CFFC;

const INK: u32 = 0x483050;
const LABEL: f32 = 16.0;

#[component]
fn ShadowCard(label: &'static str, shade: Shadow) -> impl IntoElement {
    view! {
        <col gap=24 items="center">
            <text fs=LABEL fw=500 color=INK>{label}</text>
            <g w=150 h=150 rounded=8 fill=0xFFFFFF shadow=shade />
        </col>
    }
}

#[component]
fn CircleCard(label: &'static str, shade: Shadow) -> impl IntoElement {
    view! {
        <col gap=24 items="center">
            <text fs=LABEL fw=500 color=INK>{label}</text>
            <g w=150 h=150 rounded=75 fill=0xFFFFFF shadow=shade />
        </col>
    }
}

#[component(name = "shadow_lab::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <col w="fill" h="fill" fill=HOT_BG items="center" justify="center">
            <col w="fill" gap=24 items="center" justify="center">
                <row w="fill" gap=48 px=48 items="center" justify="center">
                <ShadowCard
                    label="Typical Shadow"
                    shade=Shadow::web_like().offset_x(3.0).offset_y(6.0).blur(6.0).spread(0.0).color(Color::rgba().r(0.0).g(0.0).b(0.0).a(0.35).call()).call()
                />
                <ShadowCard
                    label="Optimized Shadow"
                    shade={Shadow::layered(Color::rgba().r(122.0 / 255.0).g(61.0 / 255.0).b(143.0 / 255.0).a(0.15).call())
                        .drops(&[(0.5, 1.0, 1.0), (1.0, 2.0, 2.0), (2.0, 4.0, 4.0), (4.0, 8.0, 8.0), (8.0, 16.0, 16.0)])}
                />
                <ShadowCard
                    label="Inset Top"
                    shade=Shadow::web_like().offset_x(0.0).offset_y(4.0).blur(12.0).spread(0.0).color(Color::rgba().r(0.0).g(0.0).b(0.0).a(0.3).call()).call().inset()
                />
                <ShadowCard
                    label="Inset Ring"
                    shade=Shadow::web_like().offset_x(0.0).offset_y(0.0).blur(12.0).spread(0.0).color(Color::rgba().r(0.0).g(0.0).b(0.0).a(0.25).call()).call().inset()
                />
                <CircleCard
                    label="Rounded Shape"
                    shade=Shadow::web_like().offset_x(0.0).offset_y(8.0).blur(16.0).spread(0.0).color(Color::rgba().r(0.0).g(0.0).b(0.0).a(0.4).call()).call()
                />
                </row>
            </col>
        </col>
    }
}
