// Responsibility: Proof that a text run tells the engine how far its shadow paints, which is the
// only fact that keeps the node's bounds — and so a chunk's cull rect and a damage rect — around it.

use super::*;
use riode_core::scene::glyph_shadow::GlyphShadow;

/// `dx=2 dy=3 blur=8 spread=1` reaches `3σ + spread + max(|dx|,|dy|)` past the box: σ is blur/2, so
/// `12 + 1 + 3`.
#[test]
fn a_shadowed_run_reports_the_shadow_reach() {
    let mut config = TextConfig::default();
    config.text_shadow = Some(
        GlyphShadow::web_like()
            .offset_x(2.0)
            .offset_y(3.0)
            .blur(8.0)
            .spread(1.0)
            .color(riode_core::foundation::Color::BLACK)
            .call(),
    );
    let leaf = TextLeaf::new(config);
    let reach = leaf.ink_reach(&NodeStyle::default(), &NodeState::default());
    assert!((reach - 16.0).abs() < 0.01, "reach was {reach}");
}

/// No shadow, no reach: a plain run is its box, so the bounds stay the box.
#[test]
fn a_plain_run_reaches_nothing() {
    let leaf = TextLeaf::new(TextConfig::default());
    assert_eq!(
        leaf.ink_reach(&NodeStyle::default(), &NodeState::default()),
        0.0
    );
}
