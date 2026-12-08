// 03Text.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg03_F3_Marked() -> impl IntoElement {
    let mode = use_signal(BlendMode::Multiply);

    view! {
        <col gap=6>
            <text fs=15 blend="multiply">"ink that multiplies with what is under it"</text>
            <text fs=15 blend={mode}>"the same, following a signal"</text>
            // the container form: every anonymous run it owns composites that way
            <g text:blend={mode}>"a run with no <text> around it"</g>
        </col>
    }
}
