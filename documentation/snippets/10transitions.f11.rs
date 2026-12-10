// 10Transitions.mdx, fence 11 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg10_F11_Sliding(distance: f32) -> impl IntoElement {
    let exit = use_exit(std::time::Duration::from_millis(240));
    let pose = move || {
        let p = exit.progress().get();
        (Transform::from_translation(0.0, distance * p), 1.0 - p)
    };

    view! {
        <g transform={move || pose().0} opacity={move || pose().1}>"bye"</g>
    }
}
