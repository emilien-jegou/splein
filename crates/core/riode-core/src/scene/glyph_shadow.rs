// Single responsibility: the glyph-run shadow payload — the resolved, pure-data
// form of the shared shadow grammar a `DrawGlyphs` command carries.

use super::super::foundation::Color;

/// The shared payload a `DrawGlyphs` command carries behind `Arc`.
pub type SharedGlyphShadow = std::sync::Arc<GlyphShadow>;

/// One composited falloff layer of a [`GlyphShadow`], resolved to the values a
/// rasterizer consumes: a logical-px offset, a Gaussian sigma in logical px
/// (the same convention `blur=` and the box `Shadow` stage speak — a CSS blur
/// radius `b` is a sigma of `b/2`), a square-structuring-element spread in
/// logical px, and the layer's opacity multiplier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphShadowLayer {
    /// Horizontal offset, logical px.
    pub dx: f32,
    /// Vertical offset, logical px.
    pub dy: f32,
    /// Gaussian sigma, logical px. `0.0` is a hard (unblurred) silhouette.
    pub sigma: f32,
    /// Silhouette dilation, logical px. `0.0` leaves the coverage untouched.
    pub spread: f32,
    /// Opacity multiplier on the shadow colour's alpha, `0.0..=1.0`.
    pub opacity: f32,
}

impl GlyphShadowLayer {
    /// Whether this layer paints nothing: no offset, no blur, no spread.
    pub fn is_noop(&self) -> bool {
        self.dx == 0.0 && self.dy == 0.0 && self.sigma <= 0.0 && self.spread <= 0.0
    }

    /// The logical-px outset this layer's paint can reach past the run's ink
    /// bounds: offset plus the widest of blur (3σ) and spread.
    pub fn outset(&self) -> f32 {
        self.sigma * 3.0 + self.spread + self.dx.abs().max(self.dy.abs())
    }
}

/// A glyph run's shadow: one colour plus one or more resolved falloff layers.
///
/// The silhouette the engines blur is the union of the run's glyph coverage;
/// layers composite by max coverage, and the whole result is painted *under*
/// the sharp run. Authored with the same string grammar `shadow=` takes on a
/// box — the text element's literal parser builds this type from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphShadow {
    /// One colour for the whole shadow (the grammar's rule: one shadow, one colour).
    pub color: Color,
    /// Falloff layers, bottom (first) to top.
    pub layers: Vec<GlyphShadowLayer>,
}

/// The layer budget the engines composite; the box stage's uniform budget.
const MAX_LAYERS: usize = 6;

#[bon::bon]
impl GlyphShadow {
    /// The web-like form: `dx dy blur spread color` as one falloff layer.
    #[builder]
    pub fn web_like(offset_x: f32, offset_y: f32, blur: f32, spread: f32, color: Color) -> Self {
        Self {
            color,
            layers: vec![GlyphShadowLayer {
                dx: offset_x,
                dy: offset_y,
                sigma: blur * 0.5,
                spread,
                opacity: 1.0,
            }],
        }
    }

    /// The Material elevation form, resolved like the box stage's default light.
    pub fn elevation(elevation: f32) -> Self {
        Self {
            color: Color::BLACK,
            layers: vec![GlyphShadowLayer {
                dx: 0.0,
                dy: -elevation * 0.75,
                sigma: elevation * 0.75,
                spread: 0.0,
                opacity: 0.25,
            }],
        }
    }

    /// Appends one more offset/blur layer (the grammar's layered form).
    pub fn add_layer(mut self, dx: f32, dy: f32, blur: f32) -> Self {
        if self.layers.len() < MAX_LAYERS {
            self.layers.push(GlyphShadowLayer {
                dx,
                dy,
                sigma: blur * 0.5,
                spread: 0.0,
                opacity: 1.0,
            });
        }
        self
    }

    /// The grammar's `inset` spelling. A run has no box to inset into, so
    /// this is the identity: the silhouette is the ink itself.
    pub fn inset(self) -> Self {
        self
    }

    /// Sets the shadow's colour, replacing the constructor's default.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// The widest logical-px outset any layer reaches past the run's ink bounds.
    pub fn outset(&self) -> f32 {
        self.layers
            .iter()
            .map(GlyphShadowLayer::outset)
            .fold(0.0, f32::max)
    }

    /// Whether nothing would be painted: no layers, or every layer a no-op.
    pub fn is_noop(&self) -> bool {
        self.layers.iter().all(GlyphShadowLayer::is_noop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_radius_is_half_a_sigma_like_css() {
        let shadow = GlyphShadow::web_like()
            .offset_x(0.0)
            .offset_y(2.0)
            .blur(12.0)
            .spread(0.0)
            .color(Color::BLACK)
            .call();
        assert_eq!(
            shadow.layers[0].sigma, 6.0,
            "a CSS blur radius b is a sigma of b/2"
        );
        assert_eq!(shadow.layers[0].dy, 2.0);
        assert_eq!(shadow.layers[0].spread, 0.0);
    }

    #[test]
    fn the_outset_covers_offset_blur_and_spread() {
        let shadow = GlyphShadow::web_like()
            .offset_x(0.0)
            .offset_y(8.0)
            .blur(20.0)
            .spread(0.0)
            .color(Color::BLACK)
            .call();
        // 3σ (blur reach) + spread + |dy|.
        assert!((shadow.outset() - (30.0 + 0.0 + 8.0)).abs() < 1e-4);
    }

    #[test]
    fn a_zero_blur_zero_offset_shadow_is_a_noop() {
        let shadow = GlyphShadow::web_like()
            .offset_x(0.0)
            .offset_y(0.0)
            .blur(0.0)
            .spread(0.0)
            .color(Color::BLACK)
            .call();
        assert!(shadow.is_noop(), "the silhouette itself paints nothing new");
    }

    #[test]
    fn inset_is_the_identity_on_a_run() {
        let base = GlyphShadow::web_like()
            .offset_x(2.0)
            .offset_y(2.0)
            .blur(4.0)
            .spread(0.0)
            .color(Color::BLACK)
            .call();
        assert_eq!(base.clone().inset(), base, "a run has no box to inset into");
    }

    #[test]
    fn layered_shadows_append_and_cap_at_six() {
        let shadow = GlyphShadow::elevation(4.0)
            .add_layer(1.0, 1.0, 2.0)
            .add_layer(2.0, 2.0, 4.0);
        assert_eq!(shadow.layers.len(), 3);
        let capped = (0..10).fold(shadow.clone(), |s, _| s.add_layer(1.0, 1.0, 2.0));
        assert_eq!(capped.layers.len(), 6, "the box stage's uniform budget");
    }
}
