// Responsibility: End-to-end proof that a selectable run is never *invisibly* selected.
//
// The fallback material lives in `riode-core` (`foundation::Solid`), is naga-validated in
// `riode-primitives`'s composer, and reaches paint through one `unwrap_or_else` in
// `text/paint.rs`. That last link is the one nothing else covers, and its failure mode is a
// selection that simply is not there — which this project cannot check by looking. So the scene is
// compiled and its material stamps are measured: a selectable run with a span and *no*
// `selection_fill` must emit a band with line geometry, and the same run made unselectable must emit
// nothing at all.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, SceneSink};
use riode_primitives::group::group;
use riode_primitives::text::text;

/// The rects of every material stamp the compiled scene will paint.
struct Bands(Vec<(f32, f32)>);

impl SceneSink for Bands {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, m: &riode_core::scene::PlacedMaterial) {
        self.0.push((m.rect.width, m.rect.height));
    }
    fn glyphs(&mut self, _g: &riode_core::scene::PlacedGlyphs) {}
}

fn bands(engine: &Engine) -> Vec<(f32, f32)> {
    let mut sink = Bands(Vec::new());
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink.0
}

fn selected_document(selectable: bool) -> Engine {
    let mut engine = selected_document_raw(selectable);
    engine.select_all();
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// One line of text, mounted and laid out, with nothing selected yet.
fn selected_document_raw(selectable: bool) -> Engine {
    // Text shapes against the retained shaping context, which starts empty: without the embedded
    // typeface a run shapes to no lines, so the band would have no line to cover.
    riode_primitives::text::load_font(riode_primitives::text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .col()
            .w(Size::Fixed(320.0))
            .h(Size::Fixed(120.0))
            .child({
                let mut leaf = text("selectable text with no material of its own")
                    .fs(14)
                    .lh(20.0)
                    .selectable(selectable);
                // A leaf with no width measures to nothing and shapes no glyphs, so the band
                // would have no line to cover: `w="fill"` is what the demo's lines use.
                leaf.props.width = Some(Size::fill().into());
                leaf.into_element()
            })
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(320)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

#[test]
fn a_selectable_run_with_no_material_still_paints_a_band() {
    let rects = bands(&selected_document(true));
    assert!(
        !rects.is_empty(),
        "a selected run authored no material and painted no band: the selection is invisible"
    );
}

/// The control, so the test cannot pass on some *other* material: the same document made
/// unselectable stamps nothing. A text leaf paints glyphs, not surfaces.
#[test]
fn the_same_document_unselectable_stamps_nothing() {
    assert!(
        bands(&selected_document(false)).is_empty(),
        "an unselectable run must not paint a selection band"
    );
}

/// And the geometry is real: the band covers the line it highlights. A fallback applied to a
/// degenerate rect would be a band nothing can see, which is the same defect spelled differently.
#[test]
fn the_default_band_has_line_geometry() {
    let rects = bands(&selected_document(true));
    let tallest = rects.iter().map(|(_, h)| *h).fold(0.0f32, f32::max);
    let widest = rects.iter().map(|(w, _)| *w).fold(0.0f32, f32::max);
    assert!(tallest > 4.0, "the band has no height: {rects:?}");
    assert!(widest > 10.0, "the band has no width: {rects:?}");
}
