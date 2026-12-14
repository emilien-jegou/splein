// Responsibility: What a layer-shell app declares about its surface, its screens and the paint behind it.

use riode_core::foundation::LayerPaint;

/// How the surface covers its output.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SurfacePolicy {
    /// Fullscreen layer pinned to all four edges — the desktop-glass shape.
    ///
    /// A surface pinned to all four edges cannot reserve anything — there is no edge left for the
    /// compositor to shrink the desktop towards — so this policy states no zone at all.
    Fullscreen,
    /// Fixed-size bottom-anchored layer — the dock shape. Its size comes from the window declaration
    /// and its reservation from [`ExclusiveZone`].
    BottomFixed {
        /// What the compositor keeps clear for it.
        reserve: ExclusiveZone,
    },
}

/// What a surface asks the compositor to keep clear for it.
///
/// This is the one property that turns an overlay into a **dock**: a surface that reserves space
/// makes the compositor shrink the usable area for every other window, so a maximised window stops at
/// the dock's edge instead of sliding underneath it. An overlay reserves nothing — it floats over the
/// desktop and displaces nobody — which is why [`None`](Self::None) is the default and why the glass
/// demo and the dock differ by one field.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ExclusiveZone {
    /// Displace nothing: the surface floats over whatever is underneath.
    #[default]
    None,
    /// Reserve the surface's own size, on the edge it is anchored to.
    ///
    /// The dock's answer: the surface *is* the reserved space, so it cannot disagree with itself when
    /// the UI resizes.
    SelfSize,
    /// Reserve exactly this many logical px.
    ///
    /// For a surface whose visible height is smaller than its box — a bar with a hidden hover strip
    /// below it, a dock that grows a popup anchor.
    Pixels(i32),
}

impl ExclusiveZone {
    /// The protocol's number for a surface `height` logical px tall.
    ///
    /// `-1` is layer-shell's "reserve nothing", and zero is not a reservation the protocol can
    /// express: it collapses to none rather than asking the compositor for a degenerate zone.
    #[must_use]
    pub(crate) fn value(self, height: u32) -> i32 {
        let own = i32::try_from(height).unwrap_or(i32::MAX);
        match self {
            Self::None => -1,
            Self::SelfSize if own > 0 => own,
            Self::SelfSize => -1,
            Self::Pixels(pixels) if pixels > 0 => pixels,
            Self::Pixels(_) => -1,
        }
    }
}

/// Which outputs this app covers.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum OutputPolicy {
    /// One surface per screen, including screens connected while it runs. What a bar, a dock or a
    /// desktop overlay wants: a shell that covers one screen is not a shell.
    #[default]
    EveryOutput,
    /// A single surface, on the first output the compositor advertises.
    FirstOutput,
}

/// Everything a layer-shell app states about its surfaces, before it exists.
///
/// A builder, because the three decisions are independent and each has an answer that is right for
/// most apps: a fullscreen overlay that takes the pointer, over every screen, with no backdrop paint.
#[derive(Clone, Debug)]
pub struct LayerShell {
    pub(crate) namespace: String,
    pub(crate) surface: SurfacePolicy,
    pub(crate) outputs: OutputPolicy,
    pub(crate) interactive: bool,
    pub(crate) backdrop: Option<LayerPaint>,
}

impl LayerShell {
    /// A fullscreen, interactive overlay over every screen, named `namespace`.
    ///
    /// The namespace is what the compositor shows as the app's name — a rules file matches on it — so
    /// it is the app's own word, not a generated one.
    #[must_use]
    pub fn new(namespace: &str) -> Self {
        Self {
            namespace: namespace.to_owned(),
            surface: SurfacePolicy::Fullscreen,
            outputs: OutputPolicy::EveryOutput,
            interactive: true,
            backdrop: None,
        }
    }

    /// The layer shape every surface takes.
    #[must_use]
    pub fn surface(mut self, policy: SurfacePolicy) -> Self {
        self.surface = policy;
        self
    }

    /// Which screens get a surface.
    #[must_use]
    pub fn outputs(mut self, policy: OutputPolicy) -> Self {
        self.outputs = policy;
        self
    }

    /// Whether the surfaces take the pointer.
    ///
    /// `false` is a click-through overlay: it declares an empty input region, so the pointer falls
    /// through to whatever is underneath and the desktop keeps its clicks. A dock wants `true`.
    #[must_use]
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// The paint the compositor draws behind each surface, through the riode plugin.
    ///
    /// `None` keeps the compositor's own fallback — a plain blur — which is what a surface with no
    /// glass of its own wants. When one is stated, the host composes its composite chain once per
    /// configure and sends it with the surface's geometry.
    #[must_use]
    pub fn backdrop(mut self, paint: LayerPaint) -> Self {
        self.backdrop = Some(paint);
        self
    }

    /// The namespace the compositor knows this app by.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
}

#[cfg(test)]
mod tests {
    use super::{ExclusiveZone, LayerShell, OutputPolicy, SurfacePolicy};

    /// The overlay's answer: `-1` is layer-shell's "reserve nothing", and a surface that reserves
    /// nothing is the whole difference between a glass layer and a dock.
    #[test]
    fn an_overlay_reserves_nothing() {
        assert_eq!(ExclusiveZone::None.value(48), -1);
    }

    /// The dock's answer: the surface is the reserved space, so the zone follows the size the UI
    /// booted at rather than a number somebody has to keep in step.
    #[test]
    fn a_dock_reserves_its_own_height() {
        assert_eq!(ExclusiveZone::SelfSize.value(48), 48);
        assert_eq!(ExclusiveZone::SelfSize.value(120), 120);
    }

    /// A stated reservation is independent of the surface height — the bar whose visible part is
    /// shorter than its box.
    #[test]
    fn a_stated_reservation_ignores_the_surface_size() {
        assert_eq!(ExclusiveZone::Pixels(32).value(200), 32);
    }

    /// Zero is not a reservation the protocol can express, so it collapses to "none" rather than
    /// asking the compositor for a degenerate zone.
    #[test]
    fn a_zero_reservation_is_no_reservation() {
        assert_eq!(ExclusiveZone::Pixels(0).value(48), -1);
        assert_eq!(ExclusiveZone::SelfSize.value(0), -1);
    }

    /// The defaults are the desktop-glass shape: fullscreen, over every screen, taking the pointer.
    #[test]
    fn the_default_shape_is_an_interactive_overlay() {
        let shell = LayerShell::new("glass");
        assert_eq!(shell.surface, SurfacePolicy::Fullscreen);
        assert_eq!(shell.outputs, OutputPolicy::EveryOutput);
        assert!(shell.interactive);
        assert!(shell.backdrop.is_none(), "no paint means the fallback");
        assert_eq!(shell.namespace(), "glass");
    }
}
