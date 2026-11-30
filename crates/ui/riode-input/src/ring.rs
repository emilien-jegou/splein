// Responsibility: The focus ring — the material a focused control paints over itself, and the rule for when it paints at all.

use crate::focus::FocusMode;
use crate::theme::FocusTheme;
use riode_core::foundation::Chain;
use riode_primitives::primitives::stroke::Stroke;

/// Whether a control in this state shows a ring.
///
/// The rule is `:focus-visible`, and it has two clauses that are easy to conflate:
///
/// - **A press does not ring.** A control focused with the pointer is focused, but the pointer
///   already said where the user is; ringing it would be noise. Only keyboard movement draws.
/// - **A background window does not ring.** A ring that stays lit while another window has the OS
///   keyboard focus is a lie about where the next key goes.
pub fn shows(focused: bool, mode: FocusMode, window_active: bool) -> bool {
    focused && window_active && mode == FocusMode::Keyboard
}

/// The ring material: an accent annulus with a contrasting core.
///
/// Both stages are strokes, so the annulus is centred on the box edge — half its width inside, half
/// outside — and it inherits the target's `rounded` shape for free. A ring with a *gap* between the
/// box and the stroke is not expressible yet: pass outsets grow the paint coverage but the shape
/// geometry keeps reading the node box (`foundation/outsets.rs`), so the ring hugs the edge rather
/// than floating beside it. Saying so here is cheaper than a fake `offset` field nothing honours.
pub fn ring_material(theme: &FocusTheme, focused: bool, mode: FocusMode, window_active: bool) -> Chain {
    if !shows(focused, mode, window_active) {
        return Chain::empty();
    }
    let accent = Stroke::new(theme.width.max(0.5), theme.accent);
    if theme.contrast.a <= 0.0 {
        return Chain::collect([accent]);
    }
    let core = Stroke::new((theme.width * 0.5).clamp(0.5, 1.5), theme.contrast);
    Chain::collect([accent, core])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keyboard_focus_in_a_live_window_rings() {
        assert!(shows(true, FocusMode::Keyboard, true));
        assert!(!shows(true, FocusMode::Pointer, true), "a press does not ring");
        assert!(!shows(true, FocusMode::Keyboard, false), "a background window does not ring");
        assert!(!shows(false, FocusMode::Keyboard, true));
    }

    #[test]
    fn an_unfocused_control_paints_nothing_at_all() {
        let theme = FocusTheme::default();
        assert!(ring_material(&theme, false, FocusMode::Keyboard, true).is_empty());
        assert!(!ring_material(&theme, true, FocusMode::Keyboard, true).is_empty());
    }

    #[test]
    fn a_theme_without_contrast_paints_one_stage() {
        let mut theme = FocusTheme::default();
        theme.contrast.a = 0.0;
        let ring = ring_material(&theme, true, FocusMode::Keyboard, true);
        assert_eq!(ring.passes().len(), 1);
        assert_eq!(ring_material(&FocusTheme::default(), true, FocusMode::Keyboard, true).passes().len(), 2);
    }
}
