// Responsibility: The hover report — the one-line label text the inspector draws beside the cursor.

use crate::model::InspectedBox;
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::tree::{PresenceCompletion, PresencePhase};

/// Label font size, in logical px: small on purpose, it hovers over content.
pub const LABEL_SIZE: f32 = 12.0;
/// Padding around the label's glyphs, in logical px.
pub const LABEL_PAD: f32 = 4.0;

/// The label text for one inspected box: `128×32 · Button · #1C1C22`.
///
/// A box with no solid fill reports `fill none`; a box without a component or
/// key reports its kind as the role.
pub fn label(box_: &InspectedBox) -> String {
    format!(
        "{}×{} · {} · {}",
        crate::scalar::whole(box_.rect.width),
        crate::scalar::whole(box_.rect.height),
        box_.role,
        fill_text(box_.fill),
    )
}

/// The applied props of one box, in the order they were applied: `(10, fill) (10, shadow*)`.
///
/// The list is the layering decision, which the tag no longer states: `ORDER` sorts, and the name
/// breaks a tie. A trailing `*` marks a tie — this prop's order is shared, so the name is what put
/// it there. A box with no named props reports `props none`.
pub fn props(box_: &InspectedBox) -> String {
    if box_.props.is_empty() {
        return "props none".to_string();
    }
    let entries: Vec<String> = box_
        .props
        .iter()
        .map(|prop| {
            format!(
                "({}, {}{})",
                prop.order,
                prop.name,
                if prop.tied { "*" } else { "" }
            )
        })
        .collect();
    entries.join(" ")
}

/// The component arguments one box's `MANIFEST` publishes: `volume: f32 = 0.8 · muted: bool`.
///
/// The default is the author's own text, and `children` / `#[prop(expand)]` are named rather than implied,
/// because a panel drawing the list has to know which entry is the child slot. A box that is not a
/// component's root publishes nothing and reports `manifest none`.
pub fn manifest(box_: &InspectedBox) -> String {
    if box_.manifest.is_empty() {
        return "manifest none".to_string();
    }
    let entries: Vec<String> = box_
        .manifest
        .iter()
        .map(|arg| {
            let mut text = format!("{}: {}", arg.name, arg.ty);
            if let Some(default) = arg.default {
                text.push_str(" = ");
                text.push_str(default);
            }
            if arg.children {
                text.push_str(" (children)");
            }
            if arg.expand {
                text.push_str(" (expand)");
            }
            text
        })
        .collect();
    entries.join(" · ")
}

/// What this box is still animating: `leaving 0.12s · clock · blocks the swap`.
///
/// One line, and `None` for a box at rest — a box that is not going anywhere has nothing to say, and a
/// line that read `settled` on every hover would train a reader to ignore it. Both halves are the
/// point: `leaving` versus `entering` says which way, the seconds say whether it is slow, and the
/// completion kind says what it is waiting for (`clock` is a hook, `axes` is a declaration), because a
/// departure that never lands is either a long trajectory or a clock nobody advanced.
pub fn presence(box_: &InspectedBox) -> Option<String> {
    let presence = box_.presence?;
    let mut text = format!(
        "{} {:.2}s · {}",
        match presence.phase {
            PresencePhase::Leaving => "leaving",
            PresencePhase::Entering => "entering",
        },
        presence.remaining,
        match presence.completion {
            PresenceCompletion::Clock => "clock",
            PresenceCompletion::Axes => "axes",
        },
    );
    if presence.blocks {
        text.push_str(" · blocks the swap");
    }
    Some(text)
}

/// The status line for one frame's diagnostics: `frame 1204 · 3 damaged`.
pub fn status(diagnostics: &riode_core::runtime::FrameDiagnostics) -> String {
    format!(
        "frame {} · {} damaged",
        diagnostics.frame_index,
        diagnostics.spatial.damaged_rects.len()
    )
}

/// The colour as `#RRGGBB`, or `fill none` when the box paints no solid.
fn fill_text(fill: Option<Color>) -> String {
    let Some(color) = fill else {
        return "fill none".to_string();
    };
    let byte = crate::scalar::byte;
    format!(
        "#{:02X}{:02X}{:02X}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    )
}

/// The label box for `text` shaped at [`LABEL_SIZE`], padded, anchored so its
/// top-left sits at `(x, y)` but clamped inside `viewport` — a label near the
/// window's right or bottom edge flips inward instead of drawing off-window.
#[bon::builder]
pub fn label_rect(
    text: &str,
    shaped_width: f32,
    x: f32,
    y: f32,
    viewport: ResolvedRect,
) -> ResolvedRect {
    let _ = text;
    let width = shaped_width + LABEL_PAD * 2.0;
    let height = LABEL_SIZE + LABEL_PAD * 2.0;
    ResolvedRect::builder()
        .x((x + width).min(viewport.right()) - width)
        .y((y + height).min(viewport.bottom()) - height)
        .width(width)
        .height(height)
        .build()
}
