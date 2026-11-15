use riode::prelude::*;
use riode_shader::{Fill, Shadow, Shape, Stroke};

#[component]
pub fn Page() -> GroupElement {
    view! {
        <g col gap=14 align_h="center" px=16 pt=20 pb=16 w=260 shape=Shape::rounded(10.0) material=Fill::solid(0xFFFFFF) clip>
            <g col gap=10 px=6 pb=2 w="fill">
                <text s=13 weight=700 color="#000000D9" font_family="SF Pro" lh=16 w="fill">"Save this message as a draft?"</text>
                <text s=11 color="#000000D9" font_family="SF Pro" lh=14 w="fill">"This message has not been sent and contains unsaved changes. You can save it as a draft to work on later."</text>
            </g>
            <g col gap=6 w=228>
                <g row align="center" px=8 w="fill" h=28 shape=Shape::rounded(100.0) material=Fill::solid(0x0088FF) clip>
                    <text s=13 weight=500 color=0xFFFFFF font_family="SF Pro" lh=16>"Save"</text>
                </g>
                <g row align="center" px=8 w="fill" h=28 shape=Shape::rounded(100.0) clip>
                    <g w=228 h=28 absolute shape=Shape::rounded(100.0) material=Fill::solid(0xf3f3f3) opacity=0.23 />
                    <text s=13 weight=500 color=0xF52F32 font_family="SF Pro" lh=16>"Delete\nme"</text>
                </g>
                <g row align="center" px=8 w="fill" h=28 shape=Shape::rounded(100.0) material=Fill::solid(0xE6E6E6) clip>
                    <text s=13 weight=500 color="#000000D9" font_family="SF Pro" lh=16>"Cancel"</text>
                </g>
            </g>
        </g>
    }
}
