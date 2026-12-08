// 09Signals.mdx, fence 11 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F11_Gliding() -> impl IntoElement {
    let x = use_signal(0.0);
    let glide = Transition::snappy().bind(x);

    view! {
        <col gap=8>
            // the producer, so the follower is read every frame; `glide.get()` here
            // would be one read at build and the box would never move
            <g transform={move || Transform::from_translation(glide.get(), 0.0)} />
            <g on:click={move |_| x.increment()}>"nudge"</g>
        </col>
    }
}
