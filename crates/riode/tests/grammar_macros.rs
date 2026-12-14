// Responsibility: Pins the motion and geometry grammar macros — `transition!`, `drag!`,
// `transform!`, the declared phases — against the values core parses from the same words.

#![allow(dead_code)]

use riode::prelude::*;
use riode::foundation::Measure;
use std::str::FromStr;

/// A device-pixel length, spelled the way the grammar spells it.
fn pixels(value: f32) -> riode::foundation::Measure {
    use riode::foundation::{Finite, Measure};
    Measure::Pixels(Finite::constant(value))
}

#[test]
fn the_transition_macro_is_the_from_str_twin() {
    assert_eq!(transition!("spring:snappy"), Transition::snappy());
    assert_eq!(transition!("spring:bouncy"), Transition::bouncy());
    assert_eq!(transition!("spring:smooth"), Transition::smooth());
    assert_eq!(
        transition!("spring:400 34"),
        Transition::spring(Spring::new(400.0, 34.0, 1.0))
    );
    assert_eq!(
        transition!("spring:bounce=0.4:duration=0.6"),
        Transition::parse("spring:bounce=0.4:duration=0.6").expect("the grammar's own answer")
    );
    assert_eq!(
        transition!("ease-out 300ms"),
        Transition::ease(0.3).out_cubic()
    );
    assert_eq!(
        transition!("cubic-bezier(0.4, 0, 0.2, 1) 250ms"),
        Transition::ease(0.25).curve(Ease::curve(0.4, 0.0, 0.2, 1.0))
    );
}

#[test]
fn the_drag_macro_is_the_from_str_twin() {
    let parsed: DragSpec = "x snap=0,110,220 elastic=0.15 momentum"
        .parse()
        .expect("the grammar's own answer");
    assert_eq!(drag!("x snap=0,110,220 elastic=0.15 momentum"), parsed);
    assert_eq!(drag!(""), DragSpec::default());
    assert_eq!(
        drag!("y bounds=0..120"),
        DragSpec::default().axis(DragAxis::Y).bounds(0.0, 120.0)
    );
    assert_eq!(
        drag!("x transition=spring:smooth"),
        DragSpec::default().transition(Transition::smooth())
    );
}

#[test]
fn a_negative_coordinate_keeps_its_sign() {
    assert_eq!(drag!("x snap=-50,0,50").snap, vec![-50.0, 0.0, 50.0]);
}

/// The grammar has to expand where a hook does — a component body — not only where
/// a value is built, and `.bind()` is what claims the slot there. Compile-only: a
/// hook needs a scope, and the scope needs a running tree. Inside a module because `#[component]` exports a `Page_attr`
/// macro, which cannot share the crate root with the test functions.
mod snippets {
    use riode::prelude::*;

    #[component]
    pub fn Page() -> impl IntoElement {
        let drag = drag!("x snap=0,110,220 elastic=0.15 momentum").bind();
        let eased = drag!("y bounds=0..120 transition=spring:smooth").bind();
        view! {
            <col p="10pt 20pt" gap={6} w="100vw" h="60vh">
                <g attach={drag} w={220} h={36} />
                <g attach={eased} w={220} h={36} />
            </col>
        }
    }
}

/// `transition="…"` used to be the one prop grammar checked at startup: the
/// string reached the setter and `Transition::from_str`, which panics in a debug
/// build. It now lowers through the same grammar crate `transition!` calls, so
/// the attribute and the macro cannot disagree — and a misspelling
/// (`transition="spring:bonce"`) is a build error instead of a startup event.
#[test]
fn the_transition_attribute_is_built_through_the_same_grammar() {
    let via_attribute: Transition = riode::group::syntax::transition::__prop!("spring:snappy");
    assert_eq!(via_attribute, transition!("spring:snappy"));

    let spelled: Transition =
        riode::group::syntax::transition::__prop!("spring:bounce=0.4:duration=0.6");
    assert_eq!(
        spelled,
        Transition::parse("spring:bounce=0.4:duration=0.6").expect("the grammar's own answer")
    );
}

/// `p="10pt 20pt"` — the box grammar the CSS-trained author tries first. Each arity
/// lowers to the constructor that *is* that declaration, so the precedence rank
/// (`all` < axis < side) survives: `p="10pt 20pt"` is `symmetric`, not `sides`, and
/// a later `px=` still wins.
#[test]
fn the_box_spacing_grammar_lowers_every_arity() {
    let one: Padding = riode::group::syntax::p::__prop!("12pt");
    assert_eq!(one.to_array(None), [12.0; 4]);

    let pair: Padding = riode::group::syntax::p::__prop!("10pt 20pt");
    assert_eq!(pair.to_array(None), [10.0, 20.0, 10.0, 20.0]);

    let three: Padding = riode::group::syntax::p::__prop!("10pt 20pt 30pt");
    assert_eq!(three.to_array(None), [10.0, 20.0, 30.0, 20.0]);

    let four: Padding = riode::group::syntax::p::__prop!("1pt 2pt 3pt 4pt");
    assert_eq!(four.to_array(None), [1.0, 2.0, 3.0, 4.0]);

    // Every written length states its unit, and `m` is the same grammar one type over.
    let margin: Margin = riode::group::syntax::m::__prop!("10pt 20pt");
    assert_eq!(margin.to_array(None), [10.0, 20.0, 10.0, 20.0]);
}

/// The filter list is a grammar with two doors — the compile-time `filter!` and the run-time
/// `ColorMatrix::from_str` — and they read `riode-grammar::filter` between them, so the two
/// answers are one value. A list is why the grammar exists: `compose` is the matrix product, and
/// nothing else in the DSL chains functions.
#[test]
fn the_filter_macro_is_the_from_str_twin() {
    type Matrix = ColorMatrix;
    let words = "grayscale, saturate 0.5, hue-rotate 90deg";
    assert_eq!(
        filter!("grayscale, saturate 0.5, hue-rotate 90deg"),
        Matrix::from_str(words).expect("the grammar's own answer")
    );
    // The list applies left to right, so the first member is the innermost matrix.
    assert_eq!(
        filter!("invert 1, brightness 0.5"),
        Matrix::brightness(0.5).compose(&Matrix::invert(1.0))
    );
    // `none` is the identity, so a switched-off filter is still a value.
    assert_eq!(filter!("none"), Matrix::identity());
}

/// The glyph shadow, whose layers are the other list the DSL spells as a string.
#[test]
fn the_glyph_shadow_grammar_is_a_value() {
    let shadow: riode::scene::glyph_shadow::GlyphShadow = glyph_shadow!("0pt 2pt 4pt #00000066");
    assert_eq!(shadow.layers.len(), 1);
    assert!(!shadow.layers[0].is_noop());

    // `none` is the identity in both, so a disabled state is a value too.
    let flat: riode::scene::glyph_shadow::GlyphShadow = glyph_shadow!("none");
    assert!(flat.layers.iter().all(|layer| layer.is_noop()));
}

/// The literal grammar is the authority, so it accepts everything the run-time
/// twin does — including the viewport units `w="100vw"` used to refuse while
/// `Size::from("100vw")` accepted them.
#[test]
fn the_size_macro_is_the_from_str_twin() {
    // Literals, never variables: that is the macro's contract — a `&str` is what `Size::from_str` is
    // for. Both read `riode-grammar::sizing`, so this asserts the *rendering*, not two parsers'
    // agreement: the case that used to split them is `"100px"`, which the attribute accepted and the
    // run-time reader refused — and which neither takes now, because a size is laid out.
    let cases: [(&str, Size); 9] = [
        ("fill", Size::fill()),
        ("stretch", Size::fill()),
        ("fit", Size::Fit),
        ("auto", Size::Auto),
        ("fold", Size::Fold),
        ("fill-min", Size::Fold),
        ("50%", Size::Percent(0.5)),
        ("240pt", Size::Fixed(240.0)),
        ("100vw", Size::Vw(1.0)),
    ];
    let built: [Size; 9] = [
        sizing!("fill"),
        sizing!("stretch"),
        sizing!("fit"),
        sizing!("auto"),
        sizing!("fold"),
        sizing!("fill-min"),
        sizing!("50%"),
        sizing!("240pt"),
        sizing!("100vw"),
    ];
    for ((literal, expected), built) in cases.into_iter().zip(built) {
        assert_eq!(built, expected, "{literal}");
        assert_eq!(built, Size::from_str(literal).expect("the grammar's own answer"), "{literal} disagrees with its twin");
    }
    assert_eq!(Size::from_str("60vh").expect("vh"), Size::Vh(0.6));
    assert_eq!(Size::from_str("80vmin").expect("vmin"), Size::Vmin(0.8));
    assert_eq!(Size::from_str("50vmax").expect("vmax"), Size::Vmax(0.5));
    assert_eq!(sizing!("80vmin"), Size::Vmin(0.8));
    // A size is laid out, so the device unit is refused rather than converted — and the sentence
    // says why, in both doors.
    let device = Size::from_str("240px").expect_err("a size cannot be a device unit");
    assert!(device.contains("device unit"), "{device}");
    // A refusal is a sentence naming the vocabulary, in both doors.
    let error = Size::from_str("wide").expect_err("not a size");
    assert!(error.contains("fill"), "{error}");
    // A written size names its unit: `240` is refused here as it is at the attribute, and the
    // unquoted `w=240` is the spelling that needs none.
    let bare = Size::from_str("240").expect_err("a written size names its unit");
    assert!(bare.contains("states no unit"), "{bare}");
}

/// `exit=`/`enter=` is the one grammar whose build-time job is a check: the value
/// stays the string, because the phase's transition is the element's own
/// `transition=` — but the *vocabulary* is verified while compiling, so the
/// runtime parse can only fail for a `&str` that never went through the macro.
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
    let expected = Transform::from_rotation_degrees(30.0)
        .multiply(&Transform::from_translation(4.0, 0.0));
    assert_eq!(chained, expected);

    // The attribute and the run-time twin read one parser, so they are one answer.
    let parsed: Transform = "translate 4pt rotate 30".parse().expect("the grammar's own answer");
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
    assert_eq!(shadowed, same_shadow, "the word and the hex name one colour");

    // The case-insensitive spelling, because a stylesheet-trained author writes
    // `White` as often as `white`.
    let upper: (Measure, Color) = stroke!("1.5 White");
    assert_eq!(upper, (pixels(1.5), Color::WHITE));

    // Both props have a run-time twin now, and it reads the same grammar the
    // attribute does: the tuple the macro returns is the value that built it.
    let stroke: Stroke =
        "1 #FFFFFF14".parse().expect("the grammar's own answer");
    assert_eq!(
        (stroke.width, stroke.color),
        (pixels(1.0), Color::rgba8(0xFF, 0xFF, 0xFF, 0x14))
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
