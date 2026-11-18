// Diagnostic probe for the "elements stop showing after row 11" scroll bug.
//
// Structure = scroll_demo's ScrollViewRow: 24 static 48px rows (1200×1152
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
use riode_core::foundation::{Color, Material, Point, Size};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::chunk_base;
use riode_elements::group::group;
use riode_elements::scroll::ScrollViewProps;
use riode_elements::text::text;

const ROWS: usize = 24;
const ROW_H: f32 = 48.0;
const VIEW_H: f32 = 110.0;

fn ink() -> Color {
    Color::hex(0x0A0A0A)
}

fn row(index: usize) -> Element {
    let bg: Material = riode_shader::Fill::solid(0xEDEFF3).into();
    group()
        .width(Size::Fill)
        .height(ROW_H)
        .material(bg)
        .child(text(format!("row {index:02} — pack my box")).size(14.0).color(ink()).into_element())
        .into_element()
}

fn build_page(offset: &Signal<f32>) -> Element {
    let rows: Vec<Element> = (0..ROWS).map(row).collect();
    let content = group()
        .col()
        .width(Size::Fixed(1200.0))
        .height(Size::Fixed(ROWS as f32 * ROW_H))
        .children(rows);
    let scroller = ScrollViewProps::builder()
        .width(Size::Fill)
        .height(Size::Fill)
        .offset(offset.clone())
        .thumb_fill(Material::from(riode_shader::Fill::solid(Color::hex_alpha(0x0A0A0A, 0.5))))
        .children(vec![content.into_element()])
        .build();
    group()
        .col()
        .width(Size::Fill)
        .height(Size::Fill)
        .child(
            group()
                .row()
                .width(Size::Fill)
                .height(VIEW_H)
                .clip(true)
                .child(scroller)
                .into_element(),
        )
        .into_element()
}

/// Rows visible in the compiled scene at the current scroll offset:
/// (background-stamped rows, glyph-bearing rows) as row indices whose
/// device-space draw is inside-or-near the viewport band [0, VIEW_H].
/// True lowering: walks the chunk stream the way the engine does, applying
/// Push/Pull transform state, and reports each draw's device-space Y.
struct CollectingSink {
    bg: std::collections::BTreeMap<usize, f32>,
    glyphs: std::collections::BTreeMap<usize, f32>,
    scroll: f32,
    log: Vec<String>,
}

impl riode_core::scene::SceneSink for CollectingSink {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, m: &riode_core::scene::PlacedMaterial) {
        let y = m.transform.transform_point(Point::new(m.rect.x, m.rect.y)).y;
        self.log.push(format!("MAT y={y:.2}"));
        self.bg.insert(((y + self.scroll) / ROW_H).round().max(0.0) as usize, y);
    }
    fn glyphs(&mut self, g: &riode_core::scene::PlacedGlyphs) {
        let y = g.transform.transform_point(g.origin).y;
        self.log.push(format!("GLY y={y:.2}"));
        self.glyphs.insert(((y + self.scroll) / ROW_H).round().max(0.0) as usize, y);
    }
}

fn rows_present(engine: &Engine, scroll: f32) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let mut sink = CollectingSink {
        bg: Default::default(),
        glyphs: Default::default(),
        scroll,
        log: Vec::new(),
    };
    for (ci, chunk) in engine.scene().chunks.iter().enumerate() {
        if ci > 3 {
            continue; // window: thumb chunks etc. after the content
        }
        println!(
            "chunk[{ci}] origin=({:.1},{:.1}) place_ty={:.1} settled={} complete={}",
            chunk.abs_origin.x,
            chunk.abs_origin.y,
            chunk.placement.ty,
            chunk.settled,
            chunk.content_complete,
        );
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    for line in &sink.log {
        println!("  {line}");
    }
    let band = |y: f32| y > -ROW_H && y < VIEW_H + ROW_H;
    (
        sink.bg.into_iter().filter(|(_, y)| band(*y)).map(|(r, _)| r).collect(),
        sink.glyphs.into_iter().filter(|(_, y)| band(*y)).map(|(r, _)| r).collect(),
    )
}

#[test]
fn scroll_rows_stay_in_scene() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let offset = Signal::new(Rc::clone(&runtime), 0.0);
    let root = cx.enter_keyed("root", || build_page(&offset));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 960, 540);
    runtime.borrow_mut().end_build_window(true);

    engine.advance(1.0 / 60.0);
    engine.frame();

    let max_scroll = ROWS as f32 * ROW_H - VIEW_H; // 1042
    let mut failures: Vec<String> = Vec::new();

    for s in [0.0f32, 120.0, 240.0, 400.0, 528.0, 600.0, 700.0, 850.0, 1000.0, max_scroll] {
        offset.set(s);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let (bg, glyphs) = rows_present(&engine, s);
        // Expectations mirror what the engine is ALLOWED to cull:
        // - a row's background must emit whenever its 48px box overlaps the
        //   [0, VIEW_H) band (even a 1px sliver — it owns those pixels);
        // - its glyphs must emit whenever the row's text line (~18px tall at
        //   the top of the row) is on screen; glyphs fully above the window
        //   are correctly absent.
        let expected_bg: Vec<usize> = (0..ROWS)
            .filter(|&i| {
                let top = i as f32 * ROW_H - s;
                top < VIEW_H && top + ROW_H > 0.0
            })
            .collect();
        let expected_glyphs: Vec<usize> = (0..ROWS)
            .filter(|&i| {
                let top = i as f32 * ROW_H - s;
                top + 18.0 > 0.0 && top < VIEW_H
            })
            .collect();
        let missing_bg: Vec<usize> = expected_bg.iter().filter(|r| !bg.contains(r)).copied().collect();
        let missing_glyphs: Vec<usize> = expected_glyphs.iter().filter(|r| !glyphs.contains(r)).copied().collect();
        println!(
            "scroll={s:6.1}: bg {bg:?} | glyphs {glyphs:?} | missing bg {missing_bg:?} missing glyphs {missing_glyphs:?}"
        );
        if !missing_bg.is_empty() {
            failures.push(format!("scroll={s}: rows {missing_bg:?} have NO background stamp in the scene"));
        }
        if !missing_glyphs.is_empty() {
            failures.push(format!("scroll={s}: rows {missing_glyphs:?} emit NO glyphs in the scene"));
        }
    }

    assert!(
        failures.is_empty(),
        "rows missing from the compiled scene:\n{}",
        failures.join("\n")
    );
}
