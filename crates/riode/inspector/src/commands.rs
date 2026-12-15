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
    let top = ResolvedRect::builder()
        .x(rect.x)
        .y(rect.y)
        .width(rect.width)
        .height(thickness)
        .build();
    let bottom = ResolvedRect::builder()
        .x(rect.x)
        .y(rect.bottom() - thickness)
        .width(rect.width)
        .height(thickness)
        .build();
    let left = ResolvedRect::builder()
        .x(rect.x)
        .y(inner_y)
        .width(thickness)
        .height(inner_h)
        .build();
    let right = ResolvedRect::builder()
        .x(rect.right() - thickness)
        .y(inner_y)
        .width(thickness)
        .height(inner_h)
        .build();
    vec![
        fill(top, color),
        fill(bottom, color),
        fill(left, color),
        fill(right, color),
    ]
}

/// The label: badge rect first, then the shaped run's glyphs on top, inset by
/// the badge's own padding. `origin` is where the glyphs start.
#[bon::builder]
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
