// 84Units.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g w="fill" />                     // the space left in the parent
            <g w="fill(2)" />                  // twice the weight of the other fills
            <g w="fit" />                      // exactly the content — the default
            <g w="fold" />                     // the content, but shrinking beats overflowing
            <g w="50vw" />                     // half the window's width (vh, vmin, vmax too)
            <g w="min(100%, 600pt)" />         // the size, never wider than 600pt
            <g w="max(200pt, 30%)" />          // the size, never narrower than 200pt
            <g w="clamp(240pt, fill, 480pt)" />  // a share with a floor and a ceiling
        </g>
    }
}
