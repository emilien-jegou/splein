// Responsibility: Acceptance fixture 1 — a third-party `videoframe` element rendered by `view!`.
//
// The element comes from an external crate, imported explicitly. Nothing in
// `riode` or `riode-macros` knows the tag: the generic lowercase lowering emits
// `videoframe::build()` and the call-site import resolves it. The tag is not
// `video` — that name is the elements' own now, and a built-in row shadows an
// app's module of the same name.

use fixture_video_elements::videoframe;
use riode::prelude::*;

pub const HOT_TITLE: &str = "Fixture — third-party <videoframe>";
pub const HOT_WIDTH: u32 = 560;
pub const HOT_HEIGHT: u32 = 340;
pub const HOT_BG: u32 = 0x101014;

#[component(name = "fixture_video::Page")]
pub fn Page() -> impl IntoElement {
    build_ui()
}

pub fn build_ui() -> impl IntoElement {
    view! {
        <col
            w="fill"
            h="fill"
            fill=0x101014
            items="center"
            justify="center"
            gap=12.0
        >
            <text fs=15.0 color=Color::WHITE>"third-party <videoframe> tag — letterboxed by its own Primitive"</text>
            <videoframe
                src={include_image!("../images-demo/assets/pexels-valentin-ivantsov-2154772556-39599882.jpg", 640, 427)}
                w=400.0
                h=225.0
            />
        </col>
    }
}
