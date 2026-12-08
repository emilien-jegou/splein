// 48Effects.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg48_F0_Page() -> impl IntoElement {
    // one root: siblings take a <col>, a <row> or a <g>
    view! {
        <col gap=8>
            <g filter="grayscale" />
            <g filter="saturate 0.5, hue-rotate 90deg" />
            <g filter="brightness 1.2, contrast 0.9, invert 1.0" />
        </col>
    }
}
