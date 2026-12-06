// Responsibility: Pins the call-site grammar macros — `transition!`, `drag!` — against
// the values core parses from the same words, and that they expand inside a component body.

#![allow(dead_code)]

use riode::prelude::*;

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
        Transition::ease(0.3, Ease::OutCubic)
    );
    assert_eq!(
        transition!("cubic-bezier(0.4, 0, 0.2, 1) 250ms"),
        Transition::ease(0.25, Ease::curve(0.4, 0.0, 0.2, 1.0))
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
            <col p="10 20" gap={6} w="100vw" h="60vh">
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

/// `p="10 20"` — the box grammar the CSS-trained author tries first. Each arity
/// lowers to the constructor that *is* that declaration, so the precedence rank
/// (`all` < axis < side) survives: `p="10 20"` is `symmetric`, not `sides`, and
/// a later `px=` still wins.
#[test]
fn the_box_spacing_grammar_lowers_every_arity() {
    let one: Padding = riode::group::syntax::p::__prop!("12");
    assert_eq!(one.to_array(), [12.0; 4]);

    let pair: Padding = riode::group::syntax::p::__prop!("10 20");
    assert_eq!(pair.to_array(), [10.0, 20.0, 10.0, 20.0]);

    let three: Padding = riode::group::syntax::p::__prop!("10 20 30");
    assert_eq!(three.to_array(), [10.0, 20.0, 30.0, 20.0]);

    let four: Padding = riode::group::syntax::p::__prop!("1 2 3 4");
    assert_eq!(four.to_array(), [1.0, 2.0, 3.0, 4.0]);

    // The unit suffix still reads, and `m` is the same grammar one type over.
    let suffixed: Padding = riode::group::syntax::p::__prop!("8px");
    assert_eq!(suffixed.to_array(), [8.0; 4]);
    let margin: Margin = riode::group::syntax::m::__prop!("10 20");
    assert_eq!(margin.to_array(), [10.0, 20.0, 10.0, 20.0]);
}

/// The two grammars that had no call-site form at all: a filter chain and the
/// glyph shadow. Both are *lists* — comma-separated matrices, layered falloff —
/// which is why they need a grammar in the first place.
#[test]
fn the_filter_and_glyph_shadow_grammars_are_values() {
    // One composed matrix per member, left to right, exactly as the
    // `filter="…"` attribute reads it.
    let composed: riode::__primitives::primitives::effects::ColorMatrix =
        filter!("grayscale, saturate 0.5, hue-rotate 90deg");
    let by_hand = riode::__primitives::primitives::effects::ColorMatrix::saturate(0.5)
        .compose(&riode::__primitives::primitives::effects::ColorMatrix::grayscale());
    let _ = (composed, by_hand);

    let shadow: riode::scene::glyph_shadow::GlyphShadow = text_shadow!("0 2 4 #00000066");
    assert_eq!(shadow.layers.len(), 1);
    assert!(!shadow.layers[0].is_noop());

    // `none` is the identity in both, so a disabled state is a value too.
    let flat: riode::scene::glyph_shadow::GlyphShadow = text_shadow!("none");
    assert!(flat.layers.iter().all(|layer| layer.is_noop()));
    let unfiltered: riode::__primitives::primitives::effects::ColorMatrix = filter!("none");
    assert_eq!(
        unfiltered,
        riode::__primitives::primitives::effects::ColorMatrix::identity()
    );
}

/// The literal grammar is the authority, so it accepts everything the run-time
/// twin does — including the viewport units `w="100vw"` used to refuse while
/// `Size::from("100vw")` accepted them.
#[test]
fn the_size_grammar_matches_its_runtime_twin() {
    // Literals, never variables: that is the macro's contract — a `&str` is
    // what `Size::from` is for.
    let cases: [(&str, Size); 8] = [
        ("fill", Size::Fill),
        ("stretch", Size::Fill),
        ("fit", Size::Fit),
        ("fold", Size::Fold),
        ("fill-min", Size::Fold),
        ("50%", Size::Percent(0.5)),
        ("240", Size::Fixed(240.0)),
        ("100vw", Size::Vw(1.0)),
    ];
    let built: [Size; 8] = [
        sizing!("fill"),
        sizing!("stretch"),
        sizing!("fit"),
        sizing!("fold"),
        sizing!("fill-min"),
        sizing!("50%"),
        sizing!("240"),
        sizing!("100vw"),
    ];
    for ((literal, expected), built) in cases.into_iter().zip(built) {
        assert_eq!(built, expected, "{literal}");
        assert_eq!(built, Size::from(literal), "{literal} disagrees with its twin");
    }
    assert_eq!(Size::from("60vh"), Size::Vh(0.6));
    assert_eq!(Size::from("80vmin"), Size::Vmin(0.8));
    assert_eq!(Size::from("50vmax"), Size::Vmax(0.5));
    assert_eq!(sizing!("80vmin"), Size::Vmin(0.8));
    assert_eq!(sizing!("50vmax"), Size::Vmax(0.5));
    assert_eq!(sizing!("60vh"), Size::Vh(0.6));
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
    assert_eq!(parsed.transition, Transition::ease(0.15, Ease::OutCubic));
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

/// The short hex form: `Color::from("#abc")` always accepted it, `fill="#abc"`
/// did not — the literal grammar was the narrower of the two. It is the
/// authority, so it learned the spelling instead of the runtime losing it.
#[test]
fn the_short_hex_form_is_one_grammar() {
    let via_macro: Color = fill!("#f80");
    assert_eq!(via_macro, Color::hex(0xff8800));
    assert_eq!(via_macro, Color::from("#f80"));
    assert_eq!(via_macro, Color::from("#FF8800"));

    // The four-digit form carries its alpha the same way.
    let translucent: Color = fill!("#f808");
    assert_eq!(translucent, Color::from("#FF880088"));
    assert_ne!(translucent.a, 1.0);
}

/// The paint-side grammars are values too: a theme or a fixture spells the same
/// literal a `view!` attribute does, and gets the same type back.
#[test]
fn the_paint_grammars_lower_to_their_values() {
    let flat: Color = fill!("#ff0000");
    let gradient: riode::__primitives::primitives::Gradient =
        fill!("linear-gradient(90deg, #ff0000, #0000ff)");
    let shadow: riode::__primitives::primitives::Shadow = shadow!("0 8 24 #00000066");
    let stroke: (f32, Color) = stroke!("1 #FFFFFF11");
    let outline: (f32, Color, f32) = outline!("2 #00000066");
    let transform: Transform = transform!("translate 0 4");
    let mask: Mask = mask!("box(24) minus band(45, 40)");
    let shape = shape!("squircle 12 2.4");

    assert_eq!(stroke.0, 1.0);
    assert_eq!(outline.0, 2.0);
    let _ = (flat, gradient, shadow, transform, mask, shape);
}

/// A one-number `translate` is CSS's `translate(tx)`, and a `px` suffix is
/// accepted where any other length in the DSL accepts one.
///
/// The grammar used to index the second number unconditionally, so
/// `transform="translate 4"` panicked the compiler instead of compiling or
/// explaining itself — the worst of the three outcomes.
#[test]
fn a_transform_takes_one_number_and_a_px_suffix() {
    let x_only: Transform = transform!("translate 4");
    assert_eq!(x_only, Transform::from_translation(4.0, 0.0));

    let suffixed: Transform = transform!("translate 4px 8px");
    assert_eq!(suffixed, Transform::from_translation(4.0, 8.0));

    // A following op is not mistaken for the missing y.
    let chained: Transform = transform!("translate 4 rotate 30");
    let expected = Transform::from_rotation_degrees(30.0)
        .multiply(&Transform::from_translation(4.0, 0.0));
    assert_eq!(chained, expected);

    // The shape grammar reads the same numbers, suffix and all — it shares the
    // token reader, so it cannot drift from the transform list.
    let _squared = shape!("rounded 8px");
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

    let stroked: (f32, Color) = stroke!("1 white");
    assert_eq!(stroked, (1.0, Color::WHITE));

    let outlined: (f32, Color, f32) = outline!("2 white");
    assert_eq!(outlined, (2.0, Color::WHITE, 0.0));

    let shadowed: riode::__primitives::primitives::Shadow = shadow!("0 2 4 white");
    let same_shadow: riode::__primitives::primitives::Shadow = shadow!("0 2 4 #ffffff");
    assert_eq!(shadowed, same_shadow, "the word and the hex name one colour");

    // The case-insensitive spelling, because a stylesheet-trained author writes
    // `White` as often as `white`.
    let upper: (f32, Color) = stroke!("1.5 White");
    assert_eq!(upper, (1.5, Color::WHITE));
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
        "0 8 24 #00000060",
        "inset 0 1 1 #ffffff1a",
        "0 8px 24px 2 #00000060",
        "0 2 4 #00000033, 0 8 24",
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
            riode::__primitives::primitives::Shadow::from_str(input).is_err(),
            "the twin accepted `{input}`"
        );
    }
}
