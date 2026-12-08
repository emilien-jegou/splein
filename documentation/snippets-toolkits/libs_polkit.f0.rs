// libs/polkit.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_polkit::use_polkit;

#[component]
pub fn Pgpolkit_F0_AuthDialog() -> impl IntoElement {
    let flow = use_polkit().flow().clone();
    let password = use_signal(String::new());

    let asking = flow.response_required();
    let prompt = flow.prompt();
    // the request's own message is the "why" — "Authentication is required to …"
    let message = flow.request().map(|r| r.as_ref().map(|r| r.message().to_string()));

    view! {
        <col gap=8 p=16 w=320 rounded=12 fill="#1C1C22">
            <text fs=13 color="#9CA3AF">{message.map(|m| m.unwrap_or_default())}</text>
            <text fs=14>{prompt.clone()}</text>
            if asking.get() {
                <row gap=8 justify="end">
                    <g px=12 py=6 rounded=6 fill="#3F3F46"
                       on:click={let flow = flow.clone(); move |_| flow.cancel()}>
                        "Cancel"
                    </g>
                    <g px=12 py=6 rounded=6 fill="#2563EB"
                       on:click={let flow = flow.clone(); let password = password.clone();
                                 move |_| flow.submit(&password.get())}>
                        "Unlock"
                    </g>
                </row>
            }
        </col>
    }
}
