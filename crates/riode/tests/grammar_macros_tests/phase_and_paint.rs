// Responsibility: Tests phase, paint, and shadow grammar macro parity.

use super::*;

#[test]
fn the_phase_grammar_is_checked_while_compiling() {
    use riode::dsl::presence::ExitDeclaration;

    let literal: &str = riode::group::syntax::exit::__prop!("opacity 0 y -20 ease 0.15 out");
    let parsed = ExitDeclaration::parse(literal, Transition::snappy()).expect("the same grammar");

    // `ease <secs> <curve>` overrides the element's transition.
    assert_eq!(parsed.transition, Transition::ease(0.15).out_cubic());
    assert_eq!(parsed.targets.opacity, Some(0.0));
    assert_eq!(parsed.targets.y, Some(-20.0));
    assert_eq!(parsed.targets.x, None);

    // With no `ease`, the phase rides the element's own transition.
    let riding = ExitDeclaration::parse("opacity 0", Transition::snappy()).expect("a bare phase");
    assert_eq!(riding.transition, Transition::snappy());

    // `enter=` is the same grammar, one prop over.
    let entering: &str = riode::group::syntax::enter::__prop!("y 20 stagger 0.04");
    let entering = ExitDeclaration::parse(entering, Transition::smooth()).expect("the same words");
    assert_eq!(entering.stagger, Some(0.04));
    assert_eq!(entering.targets.y, Some(20.0));

    // `scale` is a fourth axis and reads in both phases and in a scrub.
    let scaled: &str = riode::group::syntax::enter::__prop!("opacity 0 scale 0.9");
    let scaled = ExitDeclaration::parse(scaled, Transition::snappy()).expect("a scaled entrance");
    assert_eq!(scaled.targets.scale, Some(0.9), "the box is drawn at 90%");
    assert_eq!(scaled.targets.opacity, Some(0.0));
}

/// A one-number `translate` is CSS's `translate(tx)`, and a `pt` suffix is
/// accepted where any other laid-out length in the DSL accepts one.
///
/// The grammar used to index the second number unconditionally, so
/// `transform="translate 4pt"` panicked the compiler instead of compiling or
/// explaining itself — the worst of the three outcomes.
#[test]
fn a_transform_takes_one_number_and_a_pt_suffix() {
    let x_only: Transform = transform!("translate 4pt");
    assert_eq!(x_only, Transform::from_translation(4.0, 0.0));

    let suffixed: Transform = transform!("translate 4pt 8pt");
    assert_eq!(suffixed, Transform::from_translation(4.0, 8.0));

    // A following op is not mistaken for the missing y.
    let chained: Transform = transform!("translate 4pt rotate 30");
    let expected =
        Transform::from_rotation_degrees(30.0).multiply(&Transform::from_translation(4.0, 0.0));
    assert_eq!(chained, expected);

    // The attribute and the run-time twin read one parser, so they are one answer.
    let parsed: Transform = "translate 4pt rotate 30"
        .parse()
        .expect("the grammar's own answer");
    assert_eq!(chained, parsed);

    // The shape grammar reads the same numbers, suffix and all — it shares the
    // token reader, so it cannot drift from the transform list.
    let squared = shape!("rounded 8pt");
    let from_text = riode::__primitives::primitives::shapes::Shape::parse("rounded 8pt");
    assert_eq!(squared.passes.len(), from_text.passes.len());
}

/// A colour word means one thing, whichever paint prop it sits in.
///
/// `fill="white"` always worked; `stroke="1 white"` and `outline="2 white"`
/// did not, because those two grammars gated the colour on a leading `#`. The
/// same word in the same box cannot have two answers, so all three read one
/// table — and `shadow` gets it for free, since a shadow's colour token goes
/// through the same function.
#[test]
fn every_paint_prop_reads_the_same_colour_words() {
    let filled: Color = fill!("white");
    assert_eq!(filled, Color::WHITE);

    // A stroke's bare number is a **device** pixel, so the payload holds a `Measure` rather than
    // an `f32`: only the pass knows the surface it is drawn on.
    let stroked: (Measure, Color) = stroke!("1 white");
    assert_eq!(stroked, (pixels(1.0), Color::WHITE));

    let outlined: (Measure, Color, Measure) = outline!("2 white");
    assert_eq!(outlined, (pixels(2.0), Color::WHITE, Measure::ZERO));

    let shadowed: Shadow = shadow!("0pt 2pt 4pt white");
    let same_shadow: Shadow = shadow!("0pt 2pt 4pt #ffffff");
    assert_eq!(
        shadowed, same_shadow,
        "the word and the hex name one colour"
    );

    // The case-insensitive spelling, because a stylesheet-trained author writes
    // `White` as often as `white`.
    let upper: (Measure, Color) = stroke!("1.5 White");
    assert_eq!(upper, (pixels(1.5), Color::WHITE));

    // Both props have a run-time twin now, and it reads the same grammar the
    // attribute does: the tuple the macro returns is the value that built it.
    let stroke: Stroke = "1 #FFFFFF14".parse().expect("the grammar's own answer");
    assert_eq!(
        (stroke.width, stroke.color),
        (
            pixels(1.0),
            Color::rgba8().r(0xFF).g(0xFF).b(0xFF).a(0x14).call()
        )
    );
    let outline: riode::__primitives::primitives::OutsetStroke =
        "2 #6366F1 2".parse().expect("the grammar's own answer");
    assert_eq!(outline.gap, pixels(2.0));
}

/// The shadow grammar's two entry points, on one input list. `shadow=` and
/// `Shadow::from_str` disagreed for a year about what a *layer* is — the Rust side
/// split on commas *and* whitespace, so a stack could not survive both. One parser
/// now, so the fixture is the agreement rather than a migration.
///
/// The macro takes a literal, so the cases are written out: a loop would prove the
/// twin agrees with itself.
#[test]
fn the_shadow_grammar_agrees_with_its_runtime_twin() {
    use std::str::FromStr;
    /// Both paths, one input, asserting they agree.
    macro_rules! agrees {
        ($($input:literal),+ $(,)?) => {$({
            let twin = riode::__primitives::primitives::Shadow::from_str($input)
                .unwrap_or_else(|error| panic!("`{}`: {error}", $input));
            let attribute: riode::__primitives::primitives::Shadow =
                riode::group::syntax::shadow::__prop!($input);
            assert_eq!(attribute, twin, "the two paths disagreed on `{}`", $input);
        })+};
    }
    agrees!(
        "none",
        "4",
        "0pt 8pt 24pt #00000060",
        "inset 0pt 1pt 1pt #ffffff1a",
        "0pt 8pt 24pt 2pt #00000060",
        "0pt 2pt 4pt #00000033, 0pt 8pt 24pt",
    );
}

/// And they refuse the same strings. The stage's two limits on a stack — one colour,
/// a spread on the first layer only — are the grammar's rules, not each caller's.
#[test]
fn the_shadow_grammar_refuses_what_its_twin_refuses() {
    use std::str::FromStr;
    for input in [
        "0 8",
        "0 2 4 #00000033, 0 8 24 #00000026",
        "0 2 4, 0 8 24 2",
        "0 8 wide",
    ] {
        assert!(
            Shadow::from_str(input).is_err(),
            "the twin accepted `{input}`"
        );
    }
}
