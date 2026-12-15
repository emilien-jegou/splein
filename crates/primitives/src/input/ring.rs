// Responsibility: The focus ring — the material a focused control paints over itself, and the rule for when it paints at all.

use super::super::primitives::stroke::{OutsetStroke, Stroke};
use super::focus::FocusMode;
use super::theme::FocusTheme;
use riode_core::foundation::Chain;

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

/// The ring material: an accent annulus floating `theme.gap` outside the box, with a contrasting
/// hairline on the box edge.
///
/// Two stages, and the order is the point. The hairline is a plain [`Stroke`], so it hugs the edge
/// and separates the control from the gap; the accent is an [`OutsetStroke`], so it sits beside the
/// box instead of straddling its edge — `outline-offset`, which is what keeps a ring legible over a
/// control that already draws its own border. `radius` is the control's corner radius, so a rounded
/// control gets a concentric ring rather than a square one around it.
#[bon::builder]
pub fn ring_material(
    theme: &FocusTheme,
    focused: bool,
    mode: FocusMode,
    window_active: bool,
    radius: f32,
) -> Chain {
    if !shows(focused, mode, window_active) {
        return Chain::empty();
    }
    let accent =
        OutsetStroke::new(theme.width.max(0.5), theme.accent, theme.gap.max(0.0)).radius(radius);
    if theme.contrast.a <= 0.0 {
        return Chain::collect([accent]);
    }
    let core = Stroke::new((theme.width * 0.5).clamp(0.5, 1.5), theme.contrast);
    Chain::collect([core]).with_pass(accent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::foundation::Geo;

    #[test]
    fn only_keyboard_focus_in_a_live_window_rings() {
        assert!(shows(true, FocusMode::Keyboard, true));
        assert!(
            !shows(true, FocusMode::Pointer, true),
            "a press does not ring"
        );
        assert!(
            !shows(true, FocusMode::Keyboard, false),
            "a background window does not ring"
        );
        assert!(!shows(false, FocusMode::Keyboard, true));
    }

    #[test]
    fn an_unfocused_control_paints_nothing_at_all() {
        let theme = FocusTheme::default();
        assert!(ring_material()
            .theme(&theme)
            .focused(false)
            .mode(FocusMode::Keyboard)
            .window_active(true)
            .radius(0.0)
            .call()
            .is_empty());
        assert!(!ring_material()
            .theme(&theme)
            .focused(true)
            .mode(FocusMode::Keyboard)
            .window_active(true)
            .radius(0.0)
            .call()
            .is_empty());
    }

    #[test]
    fn a_theme_without_contrast_paints_one_stage() {
        let mut theme = FocusTheme::default();
        theme.contrast.a = 0.0;
        let ring = ring_material()
            .theme(&theme)
            .focused(true)
            .mode(FocusMode::Keyboard)
            .window_active(true)
            .radius(0.0)
            .call();
        assert_eq!(ring.passes().len(), 1);
        let both = ring_material()
            .theme(&FocusTheme::default())
            .focused(true)
            .mode(FocusMode::Keyboard)
            .window_active(true)
            .radius(0.0)
            .call();
        assert_eq!(both.passes().len(), 2);
        assert!(
            matches!(both.passes().last(), Some(pass) if pass.reach(&Geo::default()).outset.top > 0.0),
            "the accent stage paints outside the box, so the coverage region must grow"
        );
    }
}
