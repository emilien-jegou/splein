// Responsibility: The `Inspector` extension — box outlines, hover reports, and the keyboard toggle.

use crate::commands;
use crate::model::{self, InspectedBox};
use crate::report;
use crate::scalar::logical;
use crate::toggle::inspector_toggle;
use riode_core::app::{AppExtension, OverlayCaps, OverlayPainter};
use riode_core::foundation::{Color, Constraints, Point, ResolvedRect};
use riode_core::runtime::{Engine, FrameDiagnostics};
use riode_core::scene::GlyphRun;
use std::sync::Arc;

/// Outline colour: a red nothing in the app's own palette uses.
const OUTLINE: u32 = 0xFF3B30;
/// Hover highlight: translucent white over the hovered box's own paint.
const HIGHLIGHT: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.15,
};
/// Badge and ink colours for the two HUD lines.
const BADGE: u32 = 0x18181B;
const INK: u32 = 0xFAFAFA;
const STATUS: u32 = 0x71717A;
/// The label's offset from the cursor, in logical px, so it clears the pointer.
const CURSOR_OFFSET: f32 = 14.0;
/// The status line's inset from the viewport's top-left corner.
const INSET: f32 = 8.0;

/// The inspector overlay extension: outlines every box, reports the hovered
/// one, and toggles with `Ctrl+I` / `Cmd+I` (or `F12`). Register with
/// `App::config().extension(Inspector::new())`.
///
/// It samples the retained tree each frame through `Engine`'s own
/// [`model::sample_boxes`] — no new engine telemetry, no engine changes.
#[derive(Default)]
pub struct Inspector {
    enabled: bool,
    /// Physical-pixel cursor from the last `CursorMoved`.
    cursor_physical: Option<(f64, f64)>,
    /// The engine's scale factor, written each frame before the cursor reads.
    scale: f32,
    /// This frame's sampled boxes, in paint order.
    boxes: Vec<InspectedBox>,
    /// Command-modifier state, tracked from `ModifiersChanged`.
    #[cfg(feature = "desktop")]
    command_held: bool,
    damage: Option<ResolvedRect>,
}

impl Inspector {
    /// Starts enabled: the extension being registered *is* the mode being on,
    /// and the toggle chord switches it from the keyboard.
    pub fn new() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    /// The box under the cursor, if the cursor is over any sampled box.
    fn hovered(&self) -> Option<usize> {
        let (x, y) = self.cursor_physical?;
        model::pick_at(
            &self.boxes,
            logical(x / self.scale as f64),
            logical(y / self.scale as f64),
        )
    }

    /// Draws one line of HUD text on a dark badge whose top-left is `at`.
    fn draw_hud_line(&mut self, paint: &mut OverlayPainter<'_>, at: Point, text: &str, ink: Color) {
        let Some((run, width, height)) = shape_text(text) else {
            return;
        };
        let badge = ResolvedRect::builder()
            .x(at.x - report::LABEL_PAD)
            .y(at.y - report::LABEL_PAD)
            .width(width + report::LABEL_PAD * 2.0)
            .height(height + report::LABEL_PAD * 2.0)
            .build();
        paint.record(badge, |chunk| {
            for command in commands::label()
                .badge(badge)
                .origin(at)
                .run(run)
                .badge_color(Color::hex(BADGE))
                .ink(ink)
                .call()
            {
                chunk.push(command);
            }
        });
        self.damage = Some(match self.damage {
            Some(previous) => previous.union(&badge),
            None => badge,
        });
    }

    /// The hover label anchored at the cursor, flipped inward at the edges.
    fn draw_hover_label(&mut self, paint: &mut OverlayPainter<'_>, caps: &OverlayCaps) {
        let Some((cursor_x, cursor_y)) = self.cursor_physical else {
            return;
        };
        let Some(index) = self.hovered() else {
            return;
        };
        let inspected = &self.boxes[index];
        let text = report::label(inspected);
        let Some((run, width, height)) = shape_text(&text) else {
            return;
        };
        let logical = report::label_rect()
            .text(&text)
            .shaped_width(width)
            .x(logical(cursor_x / self.scale as f64) + CURSOR_OFFSET)
            .y(logical(cursor_y / self.scale as f64) + CURSOR_OFFSET)
            .viewport(caps.viewport)
            .call();
        let origin = Point::new(logical.x + report::LABEL_PAD, logical.y + report::LABEL_PAD);
        paint.record(logical, |chunk| {
            for command in commands::label()
                .badge(logical)
                .origin(origin)
                .run(run)
                .badge_color(Color::hex(BADGE))
                .ink(Color::hex(INK))
                .call()
            {
                chunk.push(command);
            }
        });
        // Lines under the badge, not a longer one: the applied props are the layering decision and
        // the component's own arguments are its `MANIFEST`, and either list beside `128×32 · Button`
        // would push the badge across the window. Stacked, they read as one report and neither clips
        // the other.
        let mut readouts = Vec::new();
        if let Some(presence) = report::presence(inspected) {
            readouts.push(presence);
        }
        readouts.push(report::props(inspected));
        if !inspected.manifest.is_empty() {
            readouts.push(report::manifest(inspected));
        }
        let mut top = logical.y + height + report::LABEL_PAD;
        for readout in &readouts {
            let Some((run, width, readout_height)) = shape_text(readout) else {
                continue;
            };
            let below = report::label_rect()
                .text(readout)
                .shaped_width(width)
                .x(logical.x)
                .y(top)
                .viewport(caps.viewport)
                .call();
            paint.record(below, |chunk| {
                let origin = Point::new(below.x + report::LABEL_PAD, below.y + report::LABEL_PAD);
                for command in commands::label()
                    .badge(below)
                    .origin(origin)
                    .run(run)
                    .badge_color(Color::hex(BADGE))
                    .ink(Color::hex(INK))
                    .call()
                {
                    chunk.push(command);
                }
            });
            top = below.y + readout_height + report::LABEL_PAD;
        }
        self.damage = Some(match self.damage {
            Some(previous) => previous.union(&logical),
            None => logical,
        });
    }
}

impl AppExtension for Inspector {
    fn on_update(&mut self, engine: &mut Engine) -> bool {
        if !self.enabled {
            self.boxes.clear();
            return false;
        }
        self.scale = engine.scale_factor();
        let (width, height) = engine.logical_size();
        let viewport = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(width as f32)
            .height(height as f32)
            .build();
        self.boxes = engine
            .nodes()
            .with_arena(|arena, root| model::sample_boxes(arena, root, viewport));
        true
    }

    #[cfg(feature = "desktop")]
    fn on_event(&mut self, event: &riode_core::app::InputEvent) -> bool {
        use riode_core::app::InputEvent;
        match event {
            InputEvent::PointerMoved(position) => {
                self.cursor_physical = Some((f64::from(position.x), f64::from(position.y)));
                self.enabled
            }
            InputEvent::Mods(mods) => {
                self.command_held = mods.ctrl || mods.meta;
                false
            }
            InputEvent::Key {
                code,
                down: true,
                repeat: false,
            } => {
                let toggles = inspector_toggle(code, self.command_held);
                if toggles {
                    self.enabled = !self.enabled;
                }
                toggles
            }
            _ => false,
        }
    }

    fn render_overlay(
        &mut self,
        paint: &mut OverlayPainter<'_>,
        caps: &OverlayCaps,
        diagnostics: &FrameDiagnostics,
    ) {
        if !self.enabled {
            return;
        }
        let hovered = self.hovered();
        paint.record(caps.viewport, |chunk| {
            for inspected in &self.boxes {
                for edge in commands::outline(inspected.rect, Color::hex(OUTLINE), 1.0) {
                    chunk.push(edge);
                }
                if hovered.is_some() {
                    chunk.push(commands::fill(inspected.rect, HIGHLIGHT));
                }
            }
        });
        let status = report::status(diagnostics);
        self.draw_hud_line(
            paint,
            Point::new(INSET + report::LABEL_PAD, INSET + report::LABEL_PAD),
            &status,
            Color::hex(STATUS),
        );
        self.draw_hover_label(paint, caps);
        self.damage = Some(caps.viewport);
    }

    fn overlay_damage(&self) -> Option<ResolvedRect> {
        self.damage
    }
}

/// Shapes one line of HUD text with the shared text context; `None` when no
/// font is reachable (headless or bare builds draw nothing rather than a row
/// of zero-width glyphs).
fn shape_text(text: &str) -> Option<(Arc<GlyphRun>, f32, f32)> {
    let config = riode_primitives::text::TextConfig {
        content: text.to_owned(),
        size: report::LABEL_SIZE,
        ..riode_primitives::text::TextConfig::default()
    };
    let layout = riode_primitives::text::shared_text().shape_config(
        &config,
        Constraints::UNCONSTRAINED,
        false,
    );
    (!layout.total_size.width.is_zero()).then(|| {
        (
            Arc::clone(&layout.run),
            layout.total_size.width.get(),
            layout.total_size.height.get(),
        )
    })
}
