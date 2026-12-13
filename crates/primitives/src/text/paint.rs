// Responsibility: Stamps a text run's selection bands, glyphs, and caret into the paint stream.

use std::sync::Arc;

use super::config::TextConfig;
use super::layout::TextLayout;
use super::selection::{background_bands, caret_rect_at, selection_bands, TextSelection};
use riode_core::foundation::{LayerPaint, Point};
use riode_core::input::{CaretAffinity, selection::ContentSpan};
use riode_core::scene::context::PaintContext;
use riode_core::scene::SceneCommand;

/// What the leaf's owner state contributes to one paint: the span to highlight, whether this run owns
/// the caret, and whether that caret is in its visible half of the blink this frame.
#[derive(Copy, Clone, Default)]
pub(super) struct ContentPaint {
    pub(super) selection: Option<ContentSpan>,
    pub(super) focused: bool,
    /// The blink phase, resolved before paint: `false` means this frame is one of the off ones.
    pub(super) caret_visible: bool,
    /// Caret stroke width from the caller's theme.
    pub(super) caret_width: f32,
    /// Which visual line owns a caret at a wrapped-line boundary.
    pub(super) caret_affinity: CaretAffinity,
}

impl ContentPaint {
    /// The caret byte offset, or `None` when there is nothing to draw: an
    /// uncollapsed span hides the caret, and a run with no span has no place
    /// to put one. This is the browser rule, not an approximation of it.
    fn caret_offset(self) -> Option<usize> {
        let span = self.selection?;
        (span.anchor == span.focus).then_some(span.focus)
    }
}

/// Emits a shaped run: selection highlight bands, then glyphs, then the caret.
///
/// Core contributes geometry only — one `DrawSurface` stamp per overlapped
/// line, carrying whatever material stages the caller authored on
/// `selection_fill`. The bands are plain normal-blend chains: no backdrop, no
/// overlay, so they stamp directly into the current pass behind the glyphs. With
/// no authored material the engine's own solid band is used
/// (`riode_core::foundation::default_selection_fill`), so a selectable run is
/// never *invisibly* selected. Decorations remain purged.
///
/// The caret is the exception: it is one stamp above the glyphs, drawn only when
/// the caller supplied a `caret_fill`, this run owns the selection, and the
/// blink is in its visible half. There is no default caret colour, because a
/// caret is the text's own ink and the engine does not know what that is — a
/// caret in the wrong colour reads as a broken field, where a missing one reads
/// as read-only text.
pub(super) fn emit(
    config: &TextConfig,
    layout: &Arc<TextLayout>,
    chunk_ctx: &mut PaintContext,
    content: ContentPaint,
) {
    // A span's own background goes down first: it is the ground those bytes stand on, so the
    // selection band and the glyphs both land over it. Declaration order is paint order, which is the
    // same rule a span's colour follows, so two overlapping highlights resolve the way an author
    // expects rather than the way the shaper happened to emit them.
    for band in background_bands(layout, &config.content, &config.spans) {
        let Some(fill) = band
            .span
            .and_then(|index| config.spans[index].background.clone())
        else {
            continue;
        };
        chunk_ctx.command(SceneCommand::DrawSurface {
            rect: band.rect,
            extent: band.rect,
            paint: LayerPaint {
                surface: Some(fill),
                ..LayerPaint::default()
            },
        });
    }
    if let Some(sel) = content.selection {
        // A run with a span and no material still highlights: the engine's own solid band is the
        // fallback, because an invisible selection is the one defect this project cannot see. A
        // caller that wants its own colour supplies one; nothing has to be supplied for a selection
        // to be visible at all.
        let fallback = || riode_core::foundation::default_selection_fill();
        let fill = config.selection_fill.clone().unwrap_or_else(fallback);
        // One band per line, behind the glyphs: emitted in stream order before
        // `DrawGlyphs`, each stamped directly — the engine's material path
        // composites it in place.
        let text_sel = TextSelection {
            anchor: sel.anchor,
            focus: sel.focus,
        };
        // The per-line base band first, then each styled span's own highlight
        // piece over exactly the bytes it owns (T5.3, per-span selection
        // colours): a span without its own colour leaves the base visible.
        for band in selection_bands(layout, &config.content, &text_sel, &config.spans) {
            let paint_fill = band
                .span
                .and_then(|index| config.spans[index].selection_fill.as_ref())
                .map_or_else(|| fill.clone(), |span_fill| span_fill.clone());
            chunk_ctx.command(SceneCommand::DrawSurface {
                rect: band.rect,
                extent: band.rect,
                paint: LayerPaint {
                    surface: Some(paint_fill),
                    ..LayerPaint::default()
                },
            });
        }
    }
    // One command per distinct foreground colour, built at shape time (T5.3):
    // a plain run paints its single command, a styled paragraph paints its
    // spans' colours in first-appearance order. Either way the renderer sees
    // one single-colour command per group — or, when the run splits, one
    // clip-scoped group per piece (`split=`/`mask=`, SplitText).
    if config.split.is_some() || config.mask.is_some() {
        emit_split(config, layout, chunk_ctx);
    } else {
        draw_glyph_groups(config, layout, chunk_ctx);
    }
    if !content.focused || !content.caret_visible {
        return;
    }
    let (Some(fill), Some(offset)) = (config.caret_fill.as_ref(), content.caret_offset()) else {
        return;
    };
    let Some(mut caret) = caret_rect_at(
        layout,
        &config.content,
        offset,
        content.caret_affinity,
    ) else {
        return;
    };
    if content.caret_width > 0.0 {
        caret.width = content.caret_width;
    }
    chunk_ctx.command(SceneCommand::DrawSurface {
        rect: caret,
        extent: caret,
        paint: LayerPaint {
            surface: Some(fill.clone()),
            ..LayerPaint::default()
        },
    });
}

/// One `DrawGlyphs` per distinct foreground colour — the unsplit path, and
/// the body every split piece draws through.
fn draw_glyph_groups(
    config: &TextConfig,
    layout: &Arc<TextLayout>,
    chunk_ctx: &mut PaintContext,
) {
    if layout.runs_by_color.is_empty() {
        chunk_ctx.command(SceneCommand::DrawGlyphs {
            origin: Point::ZERO,
            run: Arc::clone(&layout.run),
            color: config.color,
            shadow: config.text_shadow.clone().map(Arc::new),
        });
    } else {
        for (colour, run) in &layout.runs_by_color {
            chunk_ctx.command(SceneCommand::DrawGlyphs {
                origin: Point::ZERO,
                run: Arc::clone(run),
                color: *colour,
                shadow: config.text_shadow.clone().map(Arc::new),
            });
        }
    }
}

/// The split paint walk (`split=` + `mask=`): one clip-scoped glyph group
/// per piece.
///
/// Pieces come from the boundary math in `split::split_pieces` — the same
/// shaped run, re-clipped, never re-shaped. Each piece draws through
/// [`draw_glyph_groups`] inside its own clip: with `mask=` absent that is
/// the piece's own rect; with `mask=` set it is the containing band at the
/// mask granularity, so a piece can slide out from under its band's edges
/// without exposing neighbours' ink. The clip is the mechanism an entrance
/// animation composes with — the piece's `index`/`count`/`rect` are the
/// stagger hook that drives it.
fn emit_split(
    config: &TextConfig,
    layout: &Arc<TextLayout>,
    chunk_ctx: &mut PaintContext,
) {
    let content = &config.content;
    let split = config.split.unwrap_or_default();
    let pieces = super::split::split_pieces(layout, content, split);
    let bands = match config.mask {
        Some(mask) if mask != split => {
            Some(super::split::split_pieces(layout, content, mask))
        }
        _ => None,
    };
    for piece in &pieces {
        let clip = match &bands {
            None => Some(piece.rect),
            Some(bands) => super::split::mask_clip(piece, bands),
        };
        let Some(clip) = clip else { continue };
        chunk_ctx.with_clip(clip, |chunk_ctx| draw_glyph_groups(config, layout, chunk_ctx));
    }
}

#[cfg(test)]
#[path = "split_paint_tests.rs"]
mod split_paint_tests;

#[cfg(test)]
#[path = "background_paint_tests.rs"]
mod background_paint_tests;
