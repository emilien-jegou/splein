// 66Images.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::image::fetch_image;

#[component]
pub fn Pg66_F2_Remote() -> impl IntoElement {
    let picture = use_async(move || fetch_image("https://example.com/a.png"));

    view! {
        <col gap=8>
            match picture.get() {
                AsyncValue::Ready(Ok(source)) => {
                    <img src={source} w=320 h=200 fit="cover" />
                },
                AsyncValue::Ready(Err(_)) => {
                    <text fs=12 color="#F87171">"could not load the picture"</text>
                },
                _ => {
                    <g w=320 h=200 fill="#1C1C22" />
                },
            }
        </col>
    }
}
