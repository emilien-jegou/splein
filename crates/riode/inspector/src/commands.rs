// Responsibility: The inspector's paint vocabulary — the `SceneCommand`s that draw outlines, the hover highlight, and the label badge.

use riode_core::foundation::{Chain, Color, LayerPaint, Point, ResolvedRect, Solid};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::GlyphRun;
use std::sync::Arc;

/// A filled rect stamped as one direct `DrawSurface` — the scrubber's rule:
/// no isolation, the engine knows how to stamp a plain `LayerPaint`.
pub fn fill(rect: ResolvedRect, color: Color) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Chain::from_boxes(vec![Box::new(Solid { color })])),
            ..LayerPaint::default()
        },
    }
}

/// A hollow outline: four `thickness`-wide edge rects, so the box's own paint
/// stays visible inside. In paint order: top, bottom, left, right.
pub fn outline(rect: ResolvedRect, color: Color, thickness: f32) -> Vec<SceneCommand> {
    let inner_y = rect.y + thickness;
    let inner_h = (rect.height - thickness * 2.0).max(0.0);
    let top = ResolvedRect::new(rect.x, rect.y, rect.width, thickness);
    let bottom = ResolvedRect::new(rect.x, rect.bottom() - thickness, rect.width, thickness);
    let left = ResolvedRect::new(rect.x, inner_y, thickness, inner_h);
    let right = ResolvedRect::new(rect.right() - thickness, inner_y, thickness, inner_h);
    vec![
        fill(top, color),
        fill(bottom, color),
        fill(left, color),
        fill(right, color),
    ]
}

/// The label: badge rect first, then the shaped run's glyphs on top, inset by
/// the badge's own padding. `origin` is where the glyphs start.
pub fn label(
    badge: ResolvedRect,
    origin: Point,
    run: Arc<GlyphRun>,
    badge_color: Color,
    ink: Color,
) -> Vec<SceneCommand> {
    vec![
        fill(badge, badge_color),
        SceneCommand::DrawGlyphs {
            origin,
            run,
            color: ink,
            shadow: None,
        },
    ]
}
