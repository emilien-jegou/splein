// libs/display.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_display::{set_brightness, use_display};

#[component]
pub fn Pgdisplay_F0_Brightness() -> impl IntoElement {
    let backlights = use_display().backlights();

    // one read: the first panel's name and its current fraction
    let panel = backlights.map(|list| list.first().map(|b| (b.name.clone(), b.level())));

    // one write: the same fraction, clamped where a slider would clamp it
    let nudge = {
        let backlights = backlights.clone();
        move |delta: f32| {
            if let Some(b) = backlights.get().first() {
                set_brightness(&b.name, (b.level() + delta).clamp(0.05, 1.0));
            }
        }
    };

    view! {
        <row gap=8 items="center">
            <text fs=13>
                {panel.map(|p| p
                    .map(|(name, level)| format!("{name} {:.0}%", level * 100.0))
                    .unwrap_or_else(|| "no backlight".to_string()))}
            </text>
            <g px=8 py=4 rounded=6 fill="#3F3F46"
               on:click={let nudge = nudge.clone(); move |_| nudge(-0.1)}>"-"</g>
            <g px=8 py=4 rounded=6 fill="#3F3F46"
               on:click={let nudge = nudge.clone(); move |_| nudge(0.1)}>"+"</g>
        </row>
    }
}
