// Responsibility: Reorder demo page assembly, window chrome, and gesture wiring.

#[path = "./chrome.rs"]
mod chrome;
#[path = "./drag.rs"]
mod drag;
#[path = "./glide.rs"]
mod glide;
#[path = "./list.rs"]
mod list;
#[path = "./row.rs"]
mod row;

use std::rc::Rc;

use riode::dsl::flip::use_ref;
use riode::prelude::*;

use crate::motion_ui::ContentProps;
// Globs carry the components' attribute dispatches (T6.2).
#[allow(unused_imports)]
use crate::motion_ui::*;
#[allow(unused_imports)]
use chrome::*;
use drag::Drag;
use list::list;

/// Window chrome shared by the release driver (`main.rs`) and the hot entry
/// (`hot.rs`): declared once here, referenced by both — never mirrored.
pub const HOT_TITLE: &str = "Aurora — Web 04 · Drag to reorder";
pub const HOT_WIDTH: u32 = 760;
pub const HOT_HEIGHT: u32 = 660;
pub const HOT_BG: u32 = VERCEL_BG;

/// Vertical padding inside each row, in pixels.
pub const PAD: f32 = 4.0;
/// Settle spring for displaced (non-held) rows.
pub const SETTLE: Spring = Spring::new(300.0, 38.0, 1.0);
/// Rows offered for reordering.
pub const LABELS: [&str; 5] = [
    "Baseline",
    "Underline",
    "Strikethrough",
    "Highlight",
    "Squiggle",
];

/// A draggable list that reorders itself from reactive state.
#[component]
pub fn Page() -> impl IntoElement {
    let order = use_signal(LABELS.map(str::to_string).to_vec());
    let revision = use_signal(0u32);
    let held = use_signal(None::<String>);
    let grab_dy = use_signal(0.0f32);
    let want_centre = use_signal(None::<f32>);
    let gesture_at = use_gesture();
    let z_top = use_signal(0i32);

    let drag = Rc::new(Drag {
        order,
        revision,
        held,
        grab_dy,
        want_centre,
        gesture_at,
        z_top,
        list: use_ref(),
    });

    view! {
        <VercelShell
            eyebrow-label="WEB · 04 — DRAG TO REORDER"
            title="Grab a row, drop it anywhere in the list."
            copy="While held, the row follows the pointer as a compositor transform, so layout never runs. Crossing a row swaps the list once, and every other row springs from where it was to where layout now puts it. All of it is measured, so squashing the window mid-drag stays exact."
        >
            <Content>
                <VercelPanel
                    head={<VercelStrip
                        left={<VercelStat label="DRAG" value="compositor transform" />}
                        right={<VercelStat label="SWAP" value="measured FLIP" />}
                    />}
                >
                    {list(drag)}
                </VercelPanel>
            </Content>
        </VercelShell>
    }
}
