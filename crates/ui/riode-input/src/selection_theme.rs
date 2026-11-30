// Responsibility: The appearance theme for selected content and the caret — the two materials a selectable run paints from.

use riode_core::foundation::{Chain, Color};
use riode_primitives::primitives::fill::Fill;

use crate::theme::DEFAULT_ACCENT;

/// How a selection band and a caret paint.
///
/// This lives in the client layer rather than beside the text leaf because a `Chain` needs a
/// concrete stage and every stage lives in `riode-primitives` — a crate the text element must not
/// depend on. A themed default here gives apps the two materials they would otherwise hand-author,
/// without teaching the leaf about colours.
///
/// Deliberately not a full token set: it carries the numbers a band and a caret actually read.
/// Radii, surfaces and the target's own ink belong to the app.
///
/// Note what this is *for*: a themed band is a *choice*, not a requirement. A selectable run with no
/// `selection_fill` already highlights, using the engine's own solid band
/// (`riode_core::foundation::default_selection_fill`), so an app that never mentions a selection still
/// gets a visible one. The caret is the exception and has no engine default: a caret is the text's own
/// ink, which the engine does not know.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionTheme {
    /// The band's colour behind selected glyphs.
    pub accent: Color,
    /// Its alpha while the window has the OS keyboard focus. A band that is too opaque hides the
    /// very glyphs it is supposed to keep legible; browsers sit near 30%.
    pub alpha: f32,
    /// Its alpha in a background window.
    ///
    /// A selection stays visible when the window loses focus — the user must still see what will be
    /// replaced — but it recedes, because the keyboard is somewhere else.
    pub inactive_alpha: f32,
    /// Its alpha in a live window whose focus is somewhere else.
    ///
    /// The pair macOS calls *emphasized* and *unemphasized*: a band behind text the keyboard is not
    /// in is grey, not accent. Three numbers rather than two because that is three states, and
    /// receding inside one number is what makes an unfocused field look broken rather than quiet.
    pub unfocused_alpha: f32,
    /// The caret's colour. A caret marks a position in the text, so its default is the text ink.
    pub caret: Color,
}

impl Default for SelectionTheme {
    fn default() -> Self {
        Self {
            accent: Color::hex(DEFAULT_ACCENT),
            alpha: 0.30,
            inactive_alpha: 0.12,
            unfocused_alpha: 0.18,
            // A light theme's ink. A dark app sets this to its own foreground; a caret is never
            // automatic, because the colour that reads against a page is the page's business.
            caret: Color::hex(0x0A0A0A),
        }
    }
}

impl SelectionTheme {
    /// A theme that paints its band in `accent` and its caret in `ink`.
    pub fn new(accent: Color, ink: Color) -> Self {
        Self {
            accent,
            caret: ink,
            ..Self::default()
        }
    }

    /// The band's alpha for a window that is or is not focused.
    pub fn band_alpha(&self, window_active: bool) -> f32 {
        self.band_alpha_in(window_active, true)
    }

    /// The band's alpha for the three states a selection can be in.
    ///
    /// Precedence is deliberate: an inactive window wins over a blurred control, because "the
    /// keyboard is in another window" is the stronger fact and the band must not change twice when
    /// the user alt-tabs away from a field. A focused field in a live window is the emphasized case.
    pub fn band_alpha_in(&self, window_active: bool, focused: bool) -> f32 {
        let alpha = if !window_active {
            self.inactive_alpha
        } else if focused {
            self.alpha
        } else {
            self.unfocused_alpha
        };
        alpha.clamp(0.0, 1.0)
    }

    /// The material painted behind selected glyphs.
    ///
    /// Takes the focus state rather than reading it: the caller owns the window and knows whether
    /// the keyboard is here, and threading it keeps this a pure function a test can pin.
    pub fn selection_fill(&self, window_active: bool) -> Chain {
        self.selection_fill_in(window_active, true)
    }

    /// The band's material for the three states, for a caller that knows both.
    pub fn selection_fill_in(&self, window_active: bool, focused: bool) -> Chain {
        let mut band = self.accent;
        band.a = self.band_alpha_in(window_active, focused);
        Fill::solid(band).into()
    }

    /// The material painted as the caret.
    pub fn caret_fill(&self) -> Chain {
        Fill::solid(self.caret).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_recedes_in_a_background_window_without_disappearing() {
        let theme = SelectionTheme::default();
        let focused = theme.band_alpha(true);
        let blurred = theme.band_alpha(false);
        assert!(blurred < focused, "a blurred selection must recede");
        assert!(blurred > 0.0, "it must still be visible: it says what will be replaced");
        assert!(focused <= 1.0, "a band that hides the glyphs is not a band");
    }

    #[test]
    fn a_theme_paints_both_materials() {
        let theme = SelectionTheme::default();
        assert!(!theme.selection_fill(true).is_empty());
        assert!(!theme.selection_fill(false).is_empty());
        assert!(!theme.caret_fill().is_empty());
    }

    /// Three states, and the precedence between them: a window with no keyboard focus outranks a
    /// control without it, so alt-tabbing away from a field does not change the band twice.
    #[test]
    fn the_band_has_three_states_and_the_window_wins() {
        let theme = SelectionTheme::default();
        let focused = theme.band_alpha_in(true, true);
        let blurred = theme.band_alpha_in(true, false);
        let inactive = theme.band_alpha_in(false, false);
        assert!(inactive < blurred && blurred < focused, "{inactive} {blurred} {focused}");
        assert_eq!(theme.band_alpha_in(false, true), inactive, "the window has the last word");
    }

    #[test]
    fn alphas_are_clamped_rather_than_trusted() {
        let theme = SelectionTheme {
            alpha: 4.0,
            inactive_alpha: -1.0,
            ..SelectionTheme::default()
        };
        assert_eq!(theme.band_alpha(true), 1.0);
        assert_eq!(theme.band_alpha(false), 0.0);
        // The third state is clamped too, whatever a caller hands it.
        let wild = SelectionTheme {
            unfocused_alpha: 9.0,
            ..SelectionTheme::default()
        };
        assert_eq!(wild.band_alpha_in(true, false), 1.0);
    }
}
