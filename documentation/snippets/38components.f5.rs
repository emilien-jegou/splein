// 38Components.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg38_F5_Panel(props: riode::GroupPositionProps) -> impl IntoElement {
    view! {
        <g {..props} rounded=12 p=16 fill="#1C1C22">
            // ...the panel's content
        </g>
    }
}

// <Pg38_F5_Panel props={riode::GroupPositionProps::new().w(320.0).h(200.0)} />
