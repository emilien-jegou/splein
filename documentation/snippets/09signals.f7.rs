// 09Signals.mdx, fence 7 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F7_Sheet() -> impl IntoElement {
    let open = use_signal(false);

    view! {
        <g w=320 h=200
           x={Prop::Static(0.0f32).when(move || open.get(), 240.0f32)} />
    }
}
