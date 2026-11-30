// Single responsibility: Mapping the engine's cursor vocabulary onto a platform cursor and pushing it.

use super::imports::*;
use winit::window::Window;

/// The whole point of the engine vocabulary is that this table is the *only* place a platform's
/// cursor names appear. Two engine icons may share a platform one (`AllScroll` and `Move` both ask
/// for a four-way arrow on some toolkits); that is the platform's business, not the caller's.
pub fn platform_cursor(icon: CursorIcon) -> winit::window::CursorIcon {
    use winit::window::CursorIcon as W;
    match icon {
        CursorIcon::Default => W::Default,
        CursorIcon::Pointer => W::Pointer,
        CursorIcon::Ibeam => W::Text,
        CursorIcon::Crosshair => W::Crosshair,
        CursorIcon::Move => W::Move,
        CursorIcon::Grab => W::Grab,
        CursorIcon::Grabbing => W::Grabbing,
        CursorIcon::NotAllowed => W::NotAllowed,
        CursorIcon::Wait => W::Wait,
        CursorIcon::Progress => W::Progress,
        CursorIcon::Help => W::Help,
        CursorIcon::ZoomIn => W::ZoomIn,
        CursorIcon::ZoomOut => W::ZoomOut,
        CursorIcon::AllScroll => W::AllScroll,
        CursorIcon::ResizeEw => W::EwResize,
        CursorIcon::ResizeNs => W::NsResize,
        CursorIcon::ResizeNwse => W::NwseResize,
        CursorIcon::ResizeNesw => W::NeswResize,
        CursorIcon::Copy => W::Copy,
    }
}

/// Pushes the engine's cursor to the window, if it changed.
///
/// Called on every window event *and* once per frame: a scroll animation moves content under a
/// stationary pointer, so the hovered node can change without a pointer event, and a cursor that
/// only updated on input would keep pointing at what used to be under the mouse.
pub fn sync_cursor_icon(window: &Window, engine: &Engine, cursor: CursorIcon) -> CursorIcon {
    let icon = engine.cursor_icon();
    if icon == cursor {
        return cursor;
    }
    window.set_cursor_icon(platform_cursor(icon));
    icon
}
