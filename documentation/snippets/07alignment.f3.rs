// 07Alignment.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <col gap=16 w="fill">
            // centred: the boxes line up, so the type does not
            <row items="center" gap=8>
                <g text:fs=24>"120"</g>
                <g text:fs=14>"EUR"</g>
            </row>

            // on one baseline: the type lines up
            <row items="baseline" gap=8>
                <g text:fs=24>"120"</g>
                <g text:fs=14>"EUR"</g>
            </row>
        </col>
    }
}
