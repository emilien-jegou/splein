// 08Scroll.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let r = use_ref();
    let shown = r.viewport_progress().map(|v| v >= 0.3).once();   // latches: never un-reveals
    // the producer, not `shown.get()`: a plain read is one value, taken at build
    view! {
        <g bind-ref=r opacity={move || if shown.get() { 1.0 } else { 0.0 }} />
    }
}
