// libs/desktop.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_desktop::{use_desktop_entries, use_icon_theme, AppEntry};

#[component]
pub fn Pgdesktop_F0_AppList() -> impl IntoElement {
    let apps = use_desktop_entries();
    let theme = use_icon_theme("Adwaita");

    view! {
        <col gap=2 w=280>
            <for entry in apps.all().get() key={|e: &AppEntry| e.id.clone()}>
                <row gap=8 items="center" px=8 py=6 rounded=6
                     if @hovered { fill="#2A2A31" }>
                    <text fs=13>{entry.name.clone()}</text>
                    // the Exec line, expanded — exactly what a click would spawn
                    <text fs=11 color="#71717A">{entry.argv(&[]).join(" ")}</text>
                    // `has` is the check; `path` the file, `None` when the theme lacks it
                    <text fs=11 color="#71717A">
                        {if theme.has(&entry.icon) { "themed" } else { "unthemed" }}
                    </text>
                </row>
            </for>
        </col>
    }
}
