// libs/desktop.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

use riode_toolkit_desktop::{use_desktop_entries, use_icon_theme, AppEntry, IconTheme};

/// The icon question, asked outside the view.
fn Pgdesktop_F0_themed(icons: &IconTheme, icon: &str) -> &'static str {
    if icons.has(icon) { "Pgdesktop_F0_themed" } else { "unthemed" }
}

#[component]
pub fn Pgdesktop_F0_AppList() -> impl IntoElement {
    let apps = use_desktop_entries();
    let theme = use_icon_theme("Adwaita");

    view! {
        <col gap=2 w=280>
            for entry in apps.all() key={|e: &AppEntry| e.id.clone()} {
                <row gap=8 items="center" px=8 py=6 rounded=6
                     if @hovered { fill="#2A2A31" }>
                    <text fs=13>{entry.name.clone()}</text>
                    // the Exec line, expanded — exactly what a click would spawn
                    <text fs=11 color="#71717A">{entry.argv(&[]).join(" ")}</text>
                    // `has` is the check; `path` the file, `None` when the theme lacks it
                    <text fs=11 color="#71717A">
                        {Pgdesktop_F0_themed(&theme, &entry.icon)}
                    </text>
                </row>
            }
        </col>
    }
}
