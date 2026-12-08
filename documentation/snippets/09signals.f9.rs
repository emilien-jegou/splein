// 09Signals.mdx, fence 9 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F9_Ticking() -> impl IntoElement {
    let seconds = use_signal(0);
    use_interval(1.0, move || seconds.increment());

    view! { "{seconds} seconds" }
}
