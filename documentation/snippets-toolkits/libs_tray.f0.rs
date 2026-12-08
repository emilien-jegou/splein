// libs/tray.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_tray::{use_tray, TrayItem, TrayStatus};

#[component]
pub fn Pgtray_F0_Tray() -> impl IntoElement {
    let tray = use_tray();

    view! {
        <row gap=6 items="center">
            // items() is a Signal<Vec<TrayItem>>; the address is the item's identity
            <for item in tray.items().get() key={|item: &TrayItem| item.address().to_string()}>
                // Passive is "idle — the shell may hide it"; NeedsAttention wants a mark.
                // The mark is a *live* fill, not an arm: an arm tests an `@axis`, and this is a value.
                <g px=6 py=6 rounded=6
                   fill={if item.status().get() == TrayStatus::NeedsAttention {
                       Paint::solid(0x7F1D1D)
                   } else {
                       Paint::solid(0x2A2A31)
                   }}
                   on:click={let item = item.clone(); move |_| item.activate(0, 0)}>
                    <text fs=13>{item.icon_name().get()}</text>
                </g>
            </for>
        </row>
    }
}
