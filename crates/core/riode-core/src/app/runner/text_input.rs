// Single responsibility: Telling the platform whether this window takes typed text, and where its caret is.

use super::imports::*;

/// Pushes "this window accepts typed text" and the caret area to the platform.
///
/// Both are per-frame rather than per-event because focus moves without a window event: Tab moves
/// it, a click moves it, a scope pop restores it. A value pushed only by the events that change it
/// would eventually be stale, and a stale `ime_allowed` means an input method parked over a readonly
/// view, eating every key. The caret area is refreshed only when it moves, because the platform
/// re-lays out its candidate window on every call.
#[bon::builder]
pub fn sync_text_input(
    surface: &dyn Surface,
    engine: &Engine,
    allowed: bool,
    area: Option<[f32; 4]>,
) -> (bool, Option<[f32; 4]>) {
    let wants = engine.wants_text_input();
    if wants != allowed {
        surface.set_ime_allowed(wants);
    }
    if !wants {
        return (wants, None);
    }
    let Some(rect) = engine.selection_caret_rect() else {
        return (wants, area);
    };
    let next = [rect.x, rect.y, rect.width.max(1.0), rect.height.max(1.0)];
    if area == Some(next) {
        return (wants, area);
    }
    // Logical coordinates: the engine's rects already are, and the surface scales them.
    surface.set_ime_area(next);
    (wants, Some(next))
}
