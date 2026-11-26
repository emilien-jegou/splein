// Responsibility: demo3 view tree (chrome) shared by the entrypoint.

use riode::prelude::*;
use riode_primitives::props::fill;

use super::icons::AppIcons;

/// Window chrome shared by the release driver (`main.rs`) and the hot entry
/// (`hot.rs`): declared once here, referenced by both — never mirrored.
pub const HOT_TITLE: &str = "Aurora — Demo 3 (Optype Font Manager)";
pub const HOT_WIDTH: u32 = 1720;
pub const HOT_HEIGHT: u32 = 1020;
pub const HOT_BG: u32 = 0xFFFFFF;

#[component(name = "demo3::Page")]
pub fn Page() -> impl IntoElement {
    let icons = AppIcons::load();
    view! {
        <g row w="fill" h="fill" fill=0xFFFFFF>
            {super::sidebar::render_sidebar(&icons)}
            {super::canvas::render_canvas(&icons)}
            {super::inspector::render_inspector(&icons)}
        </g>
    }
}
