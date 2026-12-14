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
use riode_primitives::group::{col, group, row};
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_primitives::text::{CaretTheme, SplitGranularity};
use riode_primitives_macros::view;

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
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 200);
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
            text:glyph-shadow=GlyphShadow::web_like(0.0, 2.0, 4.0, 0.0, red())
            text:lh="140%"
            text:ls=0.5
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

/// A `{…}` child is a run when its type is text, and it is the container's run.
///
/// This is the spelling `trait IntoSplice is not satisfied` used to refuse: the run has to
/// come from the container, because only it holds the `text:` typography the child must
/// carry — a `String` cannot know it is inside `<col text:fs=40>`.
#[test]
fn a_computed_child_paints_as_the_container_s_own_run() {
    let owned = String::from("+1");
    let bound = riode_core::reactive::Prop::Static(String::from("+1"));
    // Signals and holed literals are covered in `splice_tests`: a signal belongs to the
    // runtime that owns it and a hole allocates a hook slot, neither of which survives
    // being built outside the engine this helper spins up. They reach the same `text_run`.
    for content in [
        IntoElement::into_element(view! { <col text:fs=40.0 text:color=red()>{owned}</col> }),
        IntoElement::into_element(view! { <col text:fs=40.0 text:color=red()>{bound}</col> }),
        IntoElement::into_element(view! { <col text:fs=40.0 text:color=red()>"+1"</col> }),
    ] {
        let probe = painted(content);
        assert_eq!(probe.runs.len(), 1, "one child, one run");
        assert_eq!(probe.runs[0].font_size, 40.0, "the container's `text:fs` styles it");
        assert_eq!(probe.runs[0].color, red(), "the container's `text:color` inks it");
        assert_eq!(probe.shapes(), vec![2], "the run holds the whole string");
    }
}

/// A computed child and an element child interleave exactly like literals do.
#[test]
fn a_computed_run_keeps_its_place_beside_element_children() {
    let message = String::from("Hello");
    let probe = painted(IntoElement::into_element(view! {
        <g>
            {message}
            <g text:color=red()>"Why"</g>
            "World"
        </g>
    }));
    assert_eq!(probe.shapes(), vec![5, 3, 5], "three runs, in source order");
    assert_ne!(probe.runs[0].color, red(), "the computed run keeps the default ink");
    assert_eq!(probe.runs[1].color, red(), "the middle run is the coloured one");
}

/// A hole naming a signal builds the container's run from the signal's current value.
#[test]
fn a_signal_hole_interpolates_into_the_container_s_run() {
    let probe = painted_in(|runtime| {
        let name = riode_core::reactive::Signal::new(Rc::clone(runtime), String::from("riode"));
        IntoElement::into_element(view! { <col text:fs=20.0 text:color=red()>"{name}"</col> })
    });
    assert_eq!(probe.runs.len(), 1, "the holed literal is one run");
    assert_eq!(probe.runs[0].font_size, 20.0, "the container styles it");
    assert_eq!(probe.runs[0].color, red());
    assert_eq!(probe.shapes(), vec![5], "`riode` is five glyphs");
}

/// The hole's `format!` spec survives lowering: `{:.1}` shortens `12.34` to `12.3`.
#[test]
fn a_hole_format_spec_reaches_the_run() {
    let plain = painted_in(|runtime| {
        let count = riode_core::reactive::Signal::new(Rc::clone(runtime), 12.34f32);
        IntoElement::into_element(view! { <col text:fs=20.0>"{count}"</col> })
    });
    let rounded = painted_in(|runtime| {
        let count = riode_core::reactive::Signal::new(Rc::clone(runtime), 12.34f32);
        IntoElement::into_element(view! { <col text:fs=20.0>"{count:.1}"</col> })
    });
    assert_eq!(plain.shapes(), vec![5], "`12.34`");
    assert_eq!(rounded.shapes(), vec![4], "`12.3`: the spec was not dropped");
}

/// A run written in a loop body starts from the text element's defaults, not from the typography
/// of the container around the loop.
///
/// This is "nothing is inherited" applied to control flow, not an exception to it: the body is
/// written inside the control node and built there, so there is no `text:` typography in scope
/// to spend — the same reason `<g text:fs=9><g>"Hello"</g></g>` paints `"Hello"` at 14 px.
/// Pinned so the rule, and the docs that teach it, cannot drift apart.
#[test]
fn a_run_in_a_control_flow_body_starts_from_the_text_element_defaults() {
    let probe = painted(IntoElement::into_element(view! {
        <col text:fs=40.0>
            for i in 0..2 { "ab" }
        </col>
    }));
    assert_eq!(probe.runs.len(), 2, "two rows, two runs");
    assert_eq!(
        probe.runs[0].font_size, 14.0,
        "the body is the authoring scope: the outer container's `text:fs` is not in it"
    );
}
