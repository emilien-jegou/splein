// 32ElementRef.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg32_F0_Page() -> impl IntoElement {
    let r = use_ref();          // an ElementRef, created unbound
    let measured = use_signal(None::<ResolvedRect>);
    // read after a frame has run: the ref is a pull, so it is sampled from a
    // post-layout effect (a ticker or a gesture work the same way), never at build
    let sampled = r.clone();
    use_effect_post_layout(move |_dt| measured.set(sampled.rect()));

    view! {
        <g bind-ref={r.clone()}>/* ... */</g>
    }
}
