// 03Text.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg03_F6_Counts() -> impl IntoElement {
    let n = use_signal(3);
    let unit = use_signal(0.5f64);

    view! {
        <col gap=4>
            // the signal paints itself; no `.get().to_string()`
            <text fs=13>{n}</text>
            <text fs=13>{unit}</text>
            // a formatted value is a `Computed<String>`, not a `String` field
            <text fs=13>{n.map(|v| format!("{v} items"))}</text>
        </col>
    }
}
