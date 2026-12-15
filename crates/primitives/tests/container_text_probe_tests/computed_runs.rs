// Responsibility: Tests computed container text runs and tag presets.

use super::*;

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
        assert_eq!(
            probe.runs[0].font_size, 40.0,
            "the container's `text:fs` styles it"
        );
        assert_eq!(
            probe.runs[0].color,
            red(),
            "the container's `text:color` inks it"
        );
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
    assert_ne!(
        probe.runs[0].color,
        red(),
        "the computed run keeps the default ink"
    );
    assert_eq!(
        probe.runs[1].color,
        red(),
        "the middle run is the coloured one"
    );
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
    assert_eq!(
        rounded.shapes(),
        vec![4],
        "`12.3`: the spec was not dropped"
    );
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
