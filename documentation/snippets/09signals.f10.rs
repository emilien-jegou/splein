// 09Signals.mdx, fence 10 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg09_F10_Ticking() -> impl IntoElement {
    let seconds = use_signal(0);
    use_interval(1.0, move || seconds.increment());

    view! { "{seconds} seconds" }
}
