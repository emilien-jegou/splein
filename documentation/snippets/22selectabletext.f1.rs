// 22SelectableText.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::input::InputInfo;

#[component]
pub fn Pg22_F1_Note() -> impl IntoElement {
    let seen = use_signal(String::new());

    view! {
        <col gap=6>
            <text editable=true
                  on:input={move |edit: &InputInfo| seen.set(edit.text.clone())}>"ab"</text>
            <text fs=12 color="#9CA3AF">{"typed: "}{seen}</text>
        </col>
    }
}
