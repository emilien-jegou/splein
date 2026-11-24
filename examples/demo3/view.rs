use riode::prelude::*;
use riode_primitives::props::{fill, rounded};

pub const HOT_TITLE: &str = "Aurora — Optype Font Manager";
pub const HOT_WIDTH: u32 = 1280;
pub const HOT_HEIGHT: u32 = 800;
pub const HOT_BG: u32 = 0xFFFFFF;

#[component]
fn FontCard(family: &'static str, style: &'static str, sample: &'static str) -> impl IntoElement {
    view! {
        <g col w="fill" h=180 rounded=12.0 fill=0xFFFFFF px=20 py=20 gap=14>
            <g row w="fill" align_v="center">
                <text s=14 w=600 color=0x202124>{family}</text>
                <g w="fill" />
                <text s=11 color=0x777777>{style}</text>
            </g>
            <g w="fill" h=1 fill=0xEEEEEE />
            <g w="fill" h="fill" align_v="center" align_h="center">
                <text s=34 color=0x202124>{sample}</text>
            </g>
        </g>
    }
}

#[component(name = "demo3::Page")]
pub fn Page() -> impl IntoElement {
    view! {
        <g row w="fill" h="fill" fill=0xFFFFFF>
            <g col w=232 h="fill" fill=0xF8F8F8 p=20 gap=28>
                <text s=20 w=700 color=0x202124>"Optype"</text>
                <g col w="fill" gap=4>
                    <g w="fill" h=36 rounded=8 fill=0xEAEAEA px=12 align_v="center">
                        <text s=13 w=600 color=0x202124>"All Fonts"</text>
                    </g>
                    <text s=13 color=0x555555>"Active Fonts"</text>
                    <text s=13 color=0x555555>"Favorites"</text>
                </g>
                <g col w="fill" gap=10>
                    <text s=11 w=700 color=0x999999>"FOLDERS"</text>
                    <text s=13 color=0x555555>"MySans"</text>
                    <text s=13 color=0x555555>"MySerif"</text>
                </g>
                <g h="fill" />
                <text s=11 color=0x888888>"2 families · 8 fonts"</text>
            </g>
            <g col w="fill" h="fill">
                <g row w="fill" h=64 px=28 gap=12 align_v="center">
                    <text s=20 w=700 color=0x202124>"Font library"</text>
                    <g w="fill" />
                    <g w=280 h=34 rounded=17 fill=0xF3F3F3 px=14 align_v="center">
                        <text s=13 color=0x888888>"Search fonts…"</text>
                    </g>
                </g>
                <g w="fill" h=1 fill=0xEEEEEE />
                <g col w="fill" h="fill" p=24 gap=16>
                    <g row w="fill" gap=16>
                        <FontCard family="Inter" style="Variable · 8 styles" sample="Aa" />
                        <FontCard family="Arial" style="Regular · 4 styles" sample="Aa" />
                    </g>
                    <g row w="fill" gap=16>
                        <FontCard family="Georgia" style="Regular · 4 styles" sample="Ag" />
                        <FontCard family="Monospace" style="Regular · 2 styles" sample="012" />
                    </g>
                </g>
            </g>
        </g>
    }
}
