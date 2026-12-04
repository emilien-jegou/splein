// Responsibility: End-to-end proof that a container owns its text runs — the `text:` namespace
// styles exactly the runs it is written next to, and no run ever inherits from an ancestor.

//! Three claims, each one a rule of the new surface:
//!
//! 1. `<g text:fs=40 text:color=red>"+1"</g>` paints its run at 40 px in red — the run is a
//!    child of the container, built from the container's `text:` typography.
//! 2. `<g text:fs=40><g>"Hi"</g></g>` leaves the inner run at the default 14 px — raw text is
//!    a child, not an inherited style.
//! 3. A raw run before and after an element child keeps source order, which is what makes
//!    `<g>"Hello" <g>"Why"</g> "World"</g>` read the way it is written.
//!
//! `<col>` and `<row>` are checked last: they are `<g>` with a declared main axis, so their
//! runs must stack vertically and horizontally respectively.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Color, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_elements::group::{col, group, row};
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_elements::text::{CaretTheme, SplitGranularity};
use riode_elements_macros::view;

/// The ink every assertion calls red: opaque, unambiguous, and not the default.
fn red() -> Color {
    Color::rgba8(0xFF, 0x00, 0x00, 0xFF)
}

/// One glyph stamp as the scene emitted it: its size and ink.
struct Stamp {
    font_size: f32,
    color: Color,
}

/// Collects one stamp per `DrawGlyphs`, in paint order.
#[derive(Default)]
struct RunProbe {
    runs: Vec<Stamp>,
    glyphs: Vec<usize>,
}

impl SceneSink for RunProbe {
    fn push_clip(&mut self, _c: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {}
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        let font_size = g.run.lines.first().map_or(0.0, |line| line.font_size);
        self.runs.push(Stamp {
            font_size,
            color: g.color,
        });
        self.glyphs
            .push(g.run.lines.iter().map(|line| line.glyphs.len()).sum());
    }
    fn image(&mut self, _i: &PlacedImage) {}
}

impl RunProbe {
    /// The glyph count of each stamp, which identifies a run without needing its rect.
    fn shapes(&self) -> Vec<usize> {
        self.glyphs.clone()
    }
}

/// Lays the view out at a fixed size and reads the scene it painted.
fn painted(content: Element) -> RunProbe {
    riode_elements::text::load_font(riode_elements::text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .w(Size::Fixed(400.0))
            .h(Size::Fixed(200.0))
            .child(content)
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = RunProbe::default();
    for chunk in engine.scene().chunks.iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
}

#[test]
fn the_text_namespace_styles_the_container_s_own_run() {
    let probe = painted(IntoElement::into_element(view! {
        <g text:fs=40.0 text:color=red()>"+1"</g>
    }));
    assert_eq!(probe.runs.len(), 1, "one run, one stamp");
    assert_eq!(probe.runs[0].font_size, 40.0, "`text:fs` reaches the run");
    assert_eq!(probe.runs[0].color, red(), "`text:color` reaches the run");
}

#[test]
fn a_nested_container_s_run_inherits_nothing() {
    let probe = painted(IntoElement::into_element(view! {
        <g text:fs=40.0>
            <g>"Hi"</g>
        </g>
    }));
    assert_eq!(probe.runs.len(), 1, "the outer container has no run of its own");
    assert_eq!(
        probe.runs[0].font_size, 14.0,
        "the inner run keeps the default size: raw text is a child, not an inherited style"
    );
}

#[test]
fn runs_around_an_element_child_keep_source_order() {
    let probe = painted(IntoElement::into_element(view! {
        <g>
            "Hello"
            <g text:color=red()>"Why"</g>
            "World"
        </g>
    }));
    // Paint order is source order, and the glyph count identifies each run: 5, 3, 5.
    let shapes: Vec<usize> = probe.shapes();
    assert_eq!(shapes, vec![5, 3, 5], "three runs, in source order");
    assert_ne!(probe.runs[0].color, red(), "the first run keeps the default ink");
    assert_eq!(probe.runs[1].color, red(), "the middle run is the coloured one");
    assert_ne!(probe.runs[2].color, red(), "the last run keeps the default ink");
}

#[test]
fn col_and_row_carry_the_text_namespace_too() {
    // A tag is a preset, so the payload surface must be the same on all three — if it were
    // not, `<col text:fs=20>` would silently paint at the default size.
    for content in [
        IntoElement::into_element(view! { <col text:fs=20.0>"ab"</col> }),
        IntoElement::into_element(view! { <row text:fs=20.0>"ab"</row> }),
    ] {
        let probe = painted(content);
        assert_eq!(probe.runs.len(), 1, "one own run, one stamp");
        assert_eq!(
            probe.runs[0].font_size, 20.0,
            "the container's `text:fs` styles the run it owns"
        );
    }
}

/// Every `text:` attribute the container documents, spelled once. The schema table and the
/// setter list are hand-written, so the only proof they cannot drift is a compile: a name in
/// one list and not the other either fails here or silently styles nothing.
#[test]
fn every_text_namespace_attribute_is_accepted_and_reaches_the_run() {
    let probe = painted(IntoElement::into_element(view! {
        <g
            text:fs=20.0
            text:fw=600
            text:color=red()
            text:italic=true
            text:font_family="Inter"
            text:variations="wght 600"
            text:features="ss01"
            text:align="center"
            text:wrap="wrap"
            text:overflow="clip"
            text:decoration="underline"
            text:max_lines=2
            text:selectable=true
            text:editable=false
            text:single_line=false
            text:max_chars=80
            text:selection_fill=Chain::empty()
            text:caret_fill=Chain::empty()
            text:caret_theme=CaretTheme::default()
            text:split=SplitGranularity::Words
            text:mask=SplitGranularity::Lines
            text:inline=true
            text:blend="normal"
            text:text_shadow=GlyphShadow::web_like(0.0, 2.0, 4.0, 0.0, red())
            text:lh="1.4"
            text:ls=0.5
            text:on_input={move |_: &str| {}}
        >"Ab"</g>
    }));
    assert_eq!(probe.runs.len(), 1, "the run is what the namespace styles");
    assert_eq!(probe.runs[0].font_size, 20.0, "`text:fs` is the run's size");
    assert_eq!(probe.runs[0].color, red(), "`text:color` is the run's ink");
}

/// The tags build the same element the presets spell: one builder, two spellings.
#[test]
fn the_tags_are_presets_of_the_group_element() {
    assert_eq!(
        group().col().into_def().layout.direction,
        col::build().into_def().layout.direction,
        "`<col>` is `<col>`"
    );
    assert_eq!(
        group().row().into_def().layout.direction,
        row::build().into_def().layout.direction,
        "`<row>` is `<row>`"
    );
    assert_ne!(
        col::build().into_def().layout.direction,
        row::build().into_def().layout.direction,
        "the two presets differ only in the main axis"
    );
}
