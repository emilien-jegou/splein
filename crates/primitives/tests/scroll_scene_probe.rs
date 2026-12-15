// Diagnostic probe for the "elements stop showing after row 11" scroll bug.
//
// Structure = scroll_demo's ScrollRow: 24 static 48px rows (1200×1152
// content) inside a 110px clipped viewport at the top of a 960×540 window,
// stepped through the whole scroll range while the COMPILED SCENE is
// inspected per frame. This judges scene content (which rows' commands
// exist) — not pixels.
//
// Hypothesis under test: the compile-time cull composes only translations
// down the flow step and never the node's own effective_transform (the
// scroll offset rides exactly there), so rows whose UNSCROLLED position
// misses the window are culled forever — for a 540px window and 48px rows,
// rows 0..=11 and nothing beyond.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Color, Point, Size};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::chunk_base;
use riode_primitives::group::group;
use riode_primitives::scroll::ScrollAxis;
use riode_primitives::text::text;

const ROWS: usize = 24;
const ROW_H: f32 = 48.0;
const VIEW_H: f32 = 110.0;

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
            text(format!("row {index:02} — pack my box"))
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

/// True lowering: walks the chunk stream the way the engine does, applying
/// Push/Pull transform state, and reports each draw's device-space Y.
struct CollectingSink {
    bg: std::collections::BTreeMap<usize, f32>,
    glyphs: std::collections::BTreeMap<usize, f32>,
    scroll: f32,
}

impl riode_core::scene::SceneSink for CollectingSink {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, m: &riode_core::scene::PlacedMaterial) {
        let y = m
            .transform
            .transform_point(Point::new(m.rect.x, m.rect.y))
            .y;
        self.bg
            .insert(((y + self.scroll) / ROW_H).round().max(0.0) as usize, y);
    }
    fn glyphs(&mut self, g: &riode_core::scene::PlacedGlyphs) {
        let y = g.transform.transform_point(g.origin).y;
        self.glyphs
            .insert(((y + self.scroll) / ROW_H).round().max(0.0) as usize, y);
    }
}

fn rows_present(engine: &Engine, scroll: f32) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let mut sink = CollectingSink {
        bg: Default::default(),
        glyphs: Default::default(),
        scroll,
    };
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    let band = |y: f32| y > -ROW_H && y < VIEW_H + ROW_H;
    (
        sink.bg
            .into_iter()
            .filter(|(_, y)| band(*y))
            .map(|(r, _)| r)
            .collect(),
        sink.glyphs
            .into_iter()
            .filter(|(_, y)| band(*y))
            .map(|(r, _)| r)
            .collect(),
    )
}

#[test]
fn scroll_rows_stay_in_scene() {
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

    let max_scroll = ROWS as f32 * ROW_H - VIEW_H; // 1042
    let mut failures: Vec<String> = Vec::new();

    for s in [
        0.0f32, 120.0, 240.0, 400.0, 528.0, 600.0, 700.0, 850.0, 1000.0, max_scroll,
    ] {
        offset.set(s);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let (_bg, glyphs) = rows_present(&engine, s);
        // Expectations after de-coupling the probe from riode-primitives: the
        // rows carry empty surfaces (no DrawSurface stamp — that is the
        // raster probe's business, in the wgpu crate, against hand-built
        // scenes), so the instrument here is GLYPH presence per band.
        // Glyphs must emit whenever the row's text line (~18px tall at the
        // top of the row) is on screen; glyphs fully above the window are
        // correctly absent.
        let expected_glyphs: Vec<usize> = (0..ROWS)
            .filter(|&i| {
                let top = i as f32 * ROW_H - s;
                top + 18.0 > 0.0 && top < VIEW_H
            })
            .collect();
        let missing_glyphs: Vec<usize> = expected_glyphs
            .iter()
            .filter(|r| !glyphs.contains(r))
            .copied()
            .collect();
        println!("scroll={s:6.1}: glyphs {glyphs:?} | missing glyphs {missing_glyphs:?}");
        if !missing_glyphs.is_empty() {
            failures.push(format!(
                "scroll={s}: rows {missing_glyphs:?} emit NO glyphs in the scene"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "rows missing from the compiled scene:\n{}",
        failures.join("\n")
    );
}
