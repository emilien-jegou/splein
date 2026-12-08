// 43Toolkits.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_common::{Cancel, HookResult};
use riode_toolkit_query::use_query;

// the work is a plain function, called on a backend thread
fn Pg43_F0_fetch_profile(_key: &&str, _cancel: &Cancel) -> HookResult<String> {
    Ok("Ada".to_string())
}

#[component]
pub fn Pg43_F0_Page() -> impl IntoElement {
    // 1. declare the hook in the component body
    let data = use_query("profile").fetch(Pg43_F0_fetch_profile).call();
    // 2. read it in the view — the hook re-runs the view when the data lands
    view! { <text>{data.data.get().unwrap_or_default()}</text> }
}
