// Responsibility: A top rubber band must not take content that is still inside the viewport with it.

//! Overscroll at the top moves the content *down*, so part of it leaves the viewport and part of it
//! stays. What must never happen is the part that stays going with it: a band is a translation, not
//! a disappearance.
//!
//! This drives the published offset signal directly — an app may write it, and `clamp::resolve`
//! adopts an idle write as an intent — then reads the compiled scene and the damage back. Bands are
//! stated as they reach the content: the value the signal carries *after* the frame, which is the
//! rubber-band curve's output, not the pull. A probe that asserted on the pull would be measuring
//! `shown()` twice.
//!
//! Why a scene-level test and not a pixel one: the question "is the row still being emitted" is
//! answered by the display list, and a pixel test cannot tell "culled" from "painted with the page
//! background behind it". The renderer half — is the emitted row actually repainted — is guarded by
//! the damage assertion at the end.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Color, Point, Size};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedMaterial, SceneSink,
};
use riode_primitives::group::group;
use riode_primitives::scroll::ScrollAxis;
use riode_primitives::text::text;

const ROWS: usize = 24;
const ROW_H: f32 = 48.0;
const VIEW_H: f32 = 110.0;
/// A row's text line: rows are said to be on screen when this band meets the viewport.
const LINE_H: f32 = 18.0;

fn ink() -> Color {
    Color::hex(0x0A0A0A)
}

fn row(index: usize) -> Element {
    let _bg: Chain = Chain::empty();
    group()
        .w(Size::fill())
        .h(ROW_H)
        .surface(Chain::empty())
        .child(
            text(format!("row {index:02}"))
                .fs(14.0)
                .color(ink())
                .into_element(),
        )
        .into_element()
}

fn build_page(offset: &Signal<f32>) -> Element {
    let rows: Vec<Element> = (0..ROWS).map(row).collect();
    let content = group()
        .col()
        .w(Size::Fixed(1200.0))
        .h(Size::Fixed(ROWS as f32 * ROW_H))
        .child(rows);
    let scroller = group()
        .scroll(ScrollAxis::Vertical)
        .w(Size::fill())
        .h(Size::fill())
        .offset(*offset)
        .thumb_fill(Chain::empty())
        .child(content.into_element())
        .into_element();
    group()
        .col()
        .w(Size::fill())
        .h(Size::fill())
        .child(
            group()
                .row()
                .w(Size::fill())
                .h(VIEW_H)
                .clip(true)
                .child(scroller)
                .into_element(),
        )
        .into_element()
}

/// Device-space Y of every glyph draw in the scene.
struct YSink(Vec<f32>);

impl SceneSink for YSink {
    fn push_clip(&mut self, _c: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {}
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        let y = g
            .transform
            .transform_point(Point::new(g.origin.x, g.origin.y))
            .y;
        self.0.push(y);
    }
}

fn glyph_ys(engine: &Engine) -> Vec<f32> {
    let mut sink = YSink(Vec::new());
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink.0
}

/// Every pull a wheel, a finger or a fling can produce, in the order they arrive.
const PULLS: [f32; 12] = [
    -1.0, -8.0, -20.0, -40.0, -70.0, -110.0, -200.0, -400.0, -900.0, -2_000.0, -8_000.0, -60_000.0,
];

#[test]
fn a_top_band_keeps_the_rows_that_are_still_in_view() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let offset = Signal::new(Rc::clone(&runtime), 0.0);
    let root = cx.enter_keyed("root", || build_page(&offset));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(960)
        .height(540)
        .call();
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();

    let mut failures: Vec<String> = Vec::new();
    let mut deepest = 0.0f32;
    let mut previous = 0.0f32;
    for pull in PULLS {
        offset.set(pull);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let band = offset.get();
        deepest = deepest.min(band);
        let ys = glyph_ys(&engine);

        // The band translates the whole content: a row's device y is its content y *minus* the
        // band, so a negative band (a pull past the top) moves content down the screen.
        let at = |i: usize| i as f32 * ROW_H - band;
        let on_screen: Vec<usize> = (0..ROWS)
            .filter(|&i| at(i) < VIEW_H && at(i) + LINE_H > 0.0)
            .collect();
        let missing: Vec<usize> = on_screen
            .iter()
            .filter(|&&i| !ys.iter().any(|y| (y - at(i)).abs() < 2.0))
            .copied()
            .collect();
        if !missing.is_empty() {
            failures.push(format!(
                "band {band:.2} (pull {pull}): rows {missing:?} are inside the viewport and emit no \
                 glyphs — the band took them with it"
            ));
        }

        // A chunk can be in the scene and still never be drawn: the renderer's tile index refuses
        // to bucket a box that is not a positive finite rectangle (`Tile::span` answers `None`), and
        // a chunk no bucket holds is only selected on a frame that overflows the mask. So a chunk
        // carrying a visible glyph must hand the grid a box it can tile.
        for chunk in engine.scene().iter() {
            let bounds = chunk.bounds;
            let holds_glyphs = chunk
                .commands
                .iter()
                .any(|c| matches!(c, riode_core::scene::SceneCommand::DrawGlyphs { .. }));
            if !holds_glyphs {
                continue;
            }
            let tillable = bounds.is_finite()
                && bounds.width > 0.0
                && bounds.height > 0.0
                && riode_core::scene::tiles::Tile::span(bounds).is_some();
            if !tillable {
                failures.push(format!(
                    "band {band:.2} (pull {pull}): a chunk with glyphs has bounds {bounds:?}, which \
                     the tile index cannot bucket — the renderer will never select it, so the row \
                     is in the scene and never on screen"
                ));
            }
        }

        // And the frame must be able to restore what it draws: either it repaints the whole
        // viewport, or it moves the pixels and repaints the band the move exposed. What moved is
        // this frame's change in band, not the band itself — the band is a position, the move is
        // the step between two of them.
        let content_moved = -(band - previous);
        previous = band;
        let damage = engine.current_damage();
        let whole_viewport = damage
            .rects()
            .iter()
            .any(|r| r.x <= 0.0 && r.y <= 0.0 && r.width >= 960.0 && r.height >= VIEW_H);
        let moved = damage
            .scroll_shifts()
            .iter()
            .any(|s| (s.delta.y - content_moved).abs() < 0.51);
        if !whole_viewport && !moved {
            failures.push(format!(
                "band {band:.2} (pull {pull}): damage {:?} neither covers the viewport nor records the \
                 move the content made — nothing can repaint what the band displaced",
                damage.rects()
            ));
        }
    }

    assert!(
        !failures.is_empty() || deepest <= -VIEW_H + 1.0,
        "the band never reached a full viewport; this probe did not exercise the case it states"
    );
    assert!(
        failures.is_empty(),
        "a top rubber band lost content that was still in view:\n{}",
        failures.join("\n")
    );
}
