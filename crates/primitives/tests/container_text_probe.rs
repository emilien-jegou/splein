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
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_primitives::group::{col, group, row};
use riode_primitives::text::{CaretTheme, SplitGranularity};
use riode_primitives_macros::view;

/// The ink every assertion calls red: opaque, unambiguous, and not the default.
fn red() -> Color {
    Color::rgba8().r(0xFF).g(0x00).b(0x00).a(0xFF).call()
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
    painted_in(|_| content)
}

/// Lays a view out, building it inside the runtime that will reconcile it.
///
/// A signal belongs to the engine that owns it, so a view holding one has to be built
/// against the same runtime as the engine — hence the builder rather than an element.
fn painted_in(build: impl FnOnce(&Rc<RefCell<ReactiveRuntime>>) -> Element) -> RunProbe {
    riode_primitives::text::load_font(riode_primitives::text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        // Built here, not outside: a holed literal allocates a `Computed`, and a
        // computed needs the component scope this call opens.
        let content = build(&Rc::clone(&runtime));
        group()
            .w(Size::Fixed(400.0))
            .h(Size::Fixed(200.0))
            .child(content)
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = RunProbe::default();
    for chunk in engine.scene().iter() {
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
    assert_eq!(
        probe.runs.len(),
        1,
        "the outer container has no run of its own"
    );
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
    assert_ne!(
        probe.runs[0].color,
        red(),
        "the first run keeps the default ink"
    );
    assert_eq!(
        probe.runs[1].color,
        red(),
        "the middle run is the coloured one"
    );
    assert_ne!(
        probe.runs[2].color,
        red(),
        "the last run keeps the default ink"
    );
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

/// A container's text template styles runs it builds, not a nested `<text>` element.
#[test]
fn a_nested_text_element_does_not_inherit_the_container_text_template() {
    let probe = painted(IntoElement::into_element(view! {
        <row text:fs=40.0>
            <text fs=20.0>"ab"</text>
        </row>
    }));

    assert_eq!(probe.runs.len(), 1);
    assert_eq!(
        probe.runs[0].font_size, 20.0,
        "the nested text element keeps its own typography"
    );
}

/// Every `text:` attribute the container documents, spelled once. The schema table and the
/// setter list are hand-written, so the only proof they cannot drift is a compile: a name in
/// one list and not the other either fails here or silently styles nothing.
///
/// Run **styling** only, and that is the point of the namespace: `text:` is "the runs I own", so it
/// carries values. An event is not one — a handler belongs to the tag whose state it reads, so
/// `on:input` is written on the `<text>` itself and `text:on-input` is refused by name. A container
/// that wants to *expose* a run's edit as its own event is a component with a prop, not an
/// attribute.
#[test]
fn every_text_namespace_attribute_is_accepted_and_reaches_the_run() {
    let probe = painted(IntoElement::into_element(view! {
        <g
            text:fs=20.0
            text:fw=600
            text:color=red()
            text:italic=true
            text:font-family="Inter"
            text:variations="wght 600"
            text:features="ss01"
            text:align="center"
            text:wrap="wrap"
            text:overflow="clip"
            text:decoration="underline"
            text:max-lines=2
            text:selectable=true
            text:editable=false
            text:single-line=false
            text:max-chars=80
            text:selection-fill=Chain::empty()
            text:caret-fill=Chain::empty()
            text:caret-theme=CaretTheme::default()
            text:split=SplitGranularity::Words
            text:mask=SplitGranularity::Lines
            text:inline=true
            text:blend="normal"
            text:glyph-shadow=GlyphShadow::web_like().offset_x(0.0).offset_y(2.0).blur(4.0).spread(0.0).color(red()).call()
            text:lh="140%"
            text:ls=0.5
        >"Ab"</g>
    }));
    assert_eq!(probe.runs.len(), 1, "the run is what the namespace styles");
    assert_eq!(probe.runs[0].font_size, 20.0, "`text:fs` is the run's size");
    assert_eq!(probe.runs[0].color, red(), "`text:color` is the run's ink");
}

/// The tags build the same element the presets spell: one builder, two spellings.
#[path = "container_text_probe_tests/computed_runs.rs"]
mod container_text_probe_cases;
