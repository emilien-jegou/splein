// Responsibility: dev-only frames-per-second readout drawn top-right, in its own layer.

//! A counter, not a diagnostic: one small number for "is this app actually drawing", the question a
//! demo answers wrong when it merely *looks* busy. Everything else (phase costs, percentiles,
//! hitches) is `stats.rs`, which prints and draws nothing.
//!
//! What the number means: the runner paces presentation, so this is the rate frames reached the
//! screen. An app that settled keeps presenting reused frames at the pacer's rate — a steady 60 that
//! says nothing about work — so the settled case says `IDLE` instead. The engine reporting no damage
//! for the frame is the honest signal that nothing is happening; quoting a frame rate there would be
//! quoting the pacer.
//!
//! Where it draws: its own chunk, appended after the app's chunks. It is not part of the app's tree —
//! no layout, no hot reload, no clip, no style — and the app cannot move it. Its own damage is
//! declared separately (`overlay_damage`), so a settled app stays settled instead of rebuilding a HUD
//! once per frame.
//!
//! Why not an isolated layer: measurably not worth it. A layer costs a content pass and a composite
//! pass every frame it is recorded, and in a debug build a pass is ~270 µs (measured: +655..818 µs
//! per frame, +7..10 %, for two passes and three draws). A readout that taxes the frame it is
//! reading by 7 % is reading something else. The chunk is still a different context from the app —
//! it is simply one that does not allocate a render target.
//!
//! On in debug builds unless `RIODE_FPS=0`; a release build draws nothing.

use riode::foundation::{Constraints, Outsets, ResolvedRect};
use riode::prelude::*;
use riode::scene::command::SceneCommand;
use riode::scene::GlyphRun;
use riode::text::{shared_text, TextConfig};
use std::sync::Arc;
use std::time::Instant;

/// Frames per second from a count and a window in milliseconds.
///
/// Both are widened to `f32` for one division: a count past `2^24` loses precision in that
/// widening, which is a rate printed to one decimal and not a bug.
fn rate(frames: u32, window_ms: f64) -> f32 {
    if window_ms <= 0.0 {
        return 0.0;
    }
    let per_second = f64::from(frames) * 1000.0 / window_ms;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a frame rate is drawn to one decimal: the narrowing is the label's precision"
    )]
    let shown = per_second as f32;
    shown
}

/// Glyph size, in logical pixels: small on purpose, it is a HUD and not a panel.
const SIZE: f32 = 13.0;
/// Inset from the window's top-right corner.
const MARGIN: f32 = 8.0;
/// How long a frame rate is averaged over: long enough that the digits do not flicker, short enough
/// that a stall shows up while the eye is still on it.
const WINDOW_MS: f64 = 500.0;
/// The outline: one pixel in every direction, then the fill on top.
const OUTLINE: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-1.0, -1.0),
    (1.0, -1.0),
    (-1.0, 1.0),
    (1.0, 1.0),
];
const YELLOW: u32 = 0xFFFF00;
const BLACK: u32 = 0x000000;

/// The shaped label. Reshaped only when the text changes: allocation identity is what the scene hash
/// and the engines' motion inference key on, so an unchanged label is an unchanged run.
struct Label {
    text: String,
    run: Arc<GlyphRun>,
    width: f32,
    height: f32,
}

pub(crate) struct Fps {
    frames: u32,
    started: Instant,
    /// Frames per second over the last window; `0` until the first window closes.
    rate: f32,
    label: Option<Label>,
    /// Where the last frame put its glyphs, so this frame can repaint over them.
    box_last: Option<ResolvedRect>,
    /// The text the last frame drew. Compared as well as the box because two labels of the same
    /// width (a frame rate ticking down by one, say) move nothing and still have to be redrawn.
    text_last: Option<String>,
    /// What this frame has to repaint, `None` when the label did not change or move.
    dirty: Option<ResolvedRect>,
}

impl Fps {
    pub(crate) fn new() -> Self {
        Self {
            frames: 0,
            started: Instant::now(),
            rate: 0.0,
            label: None,
            box_last: None,
            text_last: None,
            dirty: None,
        }
    }

    /// Folds this frame into the window and answers the text to draw.
    fn sample(&mut self, diagnostics: &FrameDiagnostics) -> String {
        self.frames += 1;
        let elapsed = self.started.elapsed().as_secs_f64() * 1000.0;
        if elapsed >= WINDOW_MS {
            // A frame count and a millisecond window are both whole numbers the label
            // widens; the average is the only division.
            self.rate = rate(self.frames, elapsed);
            self.frames = 0;
            self.started = Instant::now();
        }
        label(!diagnostics.spatial.damaged_rects.is_empty(), self.rate)
    }

    /// Shapes `text` for the HUD, reusing the run when the text is unchanged.
    fn run_for(&mut self, text: &str) -> Option<(Arc<GlyphRun>, f32, f32)> {
        if self.label.as_ref().is_none_or(|label| label.text != text) {
            let config = TextConfig {
                content: text.to_owned(),
                size: SIZE,
                ..TextConfig::default()
            };
            let layout = shared_text().shape_config(&config, Constraints::UNCONSTRAINED, false);
            if layout.total_size.width.is_zero() {
                // No font reachable — a headless or bare build. Draw nothing rather than a row of
                // zero-width glyphs.
                return None;
            }
            self.label = Some(Label {
                text: text.to_owned(),
                run: Arc::clone(&layout.run),
                width: layout.total_size.width.get(),
                height: layout.total_size.height.get(),
            });
        }
        let label = self.label.as_ref()?;
        Some((Arc::clone(&label.run), label.width, label.height))
    }
}

/// The text the HUD shows for one frame.
///
/// `damaged` is whether the engine repainted anything: it is the whole of the instruction, because a
/// settled app keeps presenting reused frames and any frame rate quoted for it describes the pacer.
pub(crate) fn label(damaged: bool, rate: f32) -> String {
    if damaged {
        format!("{rate:.0}")
    } else {
        "IDLE".to_string()
    }
}

impl Default for Fps {
    fn default() -> Self {
        Self::new()
    }
}

/// Debug builds only, and only when the environment did not turn it off.
fn enabled() -> bool {
    cfg!(debug_assertions) && std::env::var_os("RIODE_FPS").is_none_or(|value| value != "0")
}

impl AppExtension for Fps {
    fn render_overlay(
        &mut self,
        paint: &mut OverlayPainter<'_>,
        caps: &OverlayCaps,
        diagnostics: &FrameDiagnostics,
    ) {
        if !enabled() {
            return;
        }
        let text = self.sample(diagnostics);
        let Some((run, width, height)) = self.run_for(&text) else {
            return;
        };
        // Right aligned: the run's own measured width decides where it starts, so the digits grow
        // leftwards and the right edge never moves.
        let viewport = caps.viewport;
        let left = viewport.right() - MARGIN - width;
        let top = viewport.y + MARGIN;
        let slot = ResolvedRect::builder()
            .x(left)
            .y(top)
            .width(width)
            .height(height)
            .build();
        // A label that got narrower leaves its old digits behind: the box that gets repainted is the
        // union of where the glyphs were and where they are now. Same-width different text is the
        // case a box comparison alone misses, hence the text too.
        let relabeled = self.text_last.as_deref() != Some(text.as_str());
        self.dirty = match self.box_last {
            Some(previous) if previous == slot && !relabeled => None,
            Some(previous) => Some(previous.union(&slot).outset(Outsets::all(1.0))),
            None => Some(slot.outset(Outsets::all(1.0))),
        };
        self.box_last = Some(slot);
        self.text_last = Some(text);
        let bounds = self.dirty.unwrap_or(slot);
        let outline = Color::hex(BLACK);
        let fill = Color::hex(YELLOW);
        paint.record(bounds, |chunk| {
            // Offset copies first, then the fill: `DrawGlyphs` has no stroke, and eight one-pixel
            // offsets is the outline this size needs.
            for (dx, dy) in OUTLINE {
                chunk.push(SceneCommand::DrawGlyphs {
                    origin: Point::new(left + dx, top + dy),
                    run: Arc::clone(&run),
                    color: outline,
                    shadow: None,
                });
            }
            chunk.push(SceneCommand::DrawGlyphs {
                origin: Point::new(left, top),
                run: Arc::clone(&run),
                color: fill,
                shadow: None,
            });
        });
    }

    fn overlay_damage(&self) -> Option<ResolvedRect> {
        // Only when the label changed or moved: a HUD that damaged itself every frame would keep a
        // settled window repainting, which is the opposite of what it is there to show.
        self.dirty
    }
}
