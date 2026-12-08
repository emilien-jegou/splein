// 03Text.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg03_F1_Heading() -> impl IntoElement {
    let size = use_signal(28.0f32);         // `use_signal` takes a value, not a closure
    let ink = use_signal(Color::hex(0xFFFFFF));

    view! {
        // a condition on a run is an attribute of its container: a run holds no axes
        <col gap=8 text:fs={size} text:color={ink}
             if @hovered { text:fs=30 }>
            // the signal goes in bare when it already has the prop's type
            <text fs={size} color={ink}>"Display"</text>
            // a derived value is a closure, read where the run is measured
            <text fs={move || size.get() * 0.6}>"deck"</text>
        </col>
    }
}
