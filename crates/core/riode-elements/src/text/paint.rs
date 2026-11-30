// Responsibility: Stamps a text run's selection bands, glyphs, and caret into the paint stream.

use std::sync::Arc;

use super::config::TextConfig;
use super::layout::TextLayout;
use super::selection::{caret_rect, selection_rects, TextSelection};
use riode_core::foundation::{LayerPaint, Point};
use riode_core::input::selection::ContentSpan;
use riode_core::scene::context::PaintContext;
use riode_core::scene::SceneCommand;

/// What the leaf's owner state contributes to one paint: the span to
/// highlight, and whether this run owns the caret.
#[derive(Copy, Clone, Default)]
pub(super) struct ContentPaint {
    pub(super) selection: Option<ContentSpan>,
    pub(super) focused: bool,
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
/// `selection_fill` (concrete fill stages live in `riode-primitives`). The bands
/// are plain normal-blend chains: no backdrop, no overlay, so they stamp
/// directly into the current pass behind the glyphs. Decorations remain purged;
/// the caret is one stamp above the glyphs, drawn only when the caller supplied
/// a `caret_fill` and this run owns the selection.
pub(super) fn emit(
    config: &TextConfig,
    layout: &Arc<TextLayout>,
    chunk_ctx: &mut PaintContext,
    content: ContentPaint,
) {
    if let (Some(sel), Some(fill)) = (content.selection, config.selection_fill.as_ref()) {
        // One band per line, behind the glyphs: emitted in stream order before
        // `DrawGlyphs`, each stamped directly — the engine's material path
        // composites it in place.
        let text_sel = TextSelection {
            anchor: sel.anchor,
            focus: sel.focus,
        };
        for band in selection_rects(layout, &config.content, &text_sel) {
            chunk_ctx.command(SceneCommand::DrawSurface {
                rect: band,
                extent: band,
                paint: LayerPaint {
                    surface: Some(fill.clone()),
                    ..LayerPaint::default()
                },
            });
        }
    }
    chunk_ctx.command(SceneCommand::DrawGlyphs {
        origin: Point::ZERO,
        run: Arc::clone(&layout.run),
        color: config.color,
    });
    if !content.focused {
        return;
    }
    let (Some(fill), Some(offset)) = (config.caret_fill.as_ref(), content.caret_offset()) else {
        return;
    };
    let Some(caret) = caret_rect(layout, &config.content, offset) else {
        return;
    };
    chunk_ctx.command(SceneCommand::DrawSurface {
        rect: caret,
        extent: caret,
        paint: LayerPaint {
            surface: Some(fill.clone()),
            ..LayerPaint::default()
        },
    });
}
