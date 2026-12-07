// Responsibility: Pins the transition grammar's vocabulary and the offsets it reports.

use super::*;
use std::f32::consts::TAU;

fn spring_of(input: &str) -> Spring {
    match parse(input).expect("parses").mode {
        Mode::Spring(spring) => spring,
        Mode::Timed { .. } => panic!("expected a spring: {input}"),
    }
}

fn timed_of(input: &str) -> (f32, Ease) {
    match parse(input).expect("parses").mode {
        Mode::Timed { duration, ease } => (duration.get(), ease),
        Mode::Spring(_) => panic!("expected a timed transition: {input}"),
    }
}

/// Physics built the way the grammar builds it — the test supplies the numbers
/// an author wrote, `Physics::new` is what says they are numbers.
fn physics(stiffness: f32, damping: f32, mass: f32) -> Physics {
    Physics::new(stiffness, damping, mass).expect("finite physics")
}

/// A custom curve, as the four numbers an author writes.
fn curve(x1: f32, y1: f32, x2: f32, y2: f32) -> Ease {
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
        Finite::new(x1),
        Finite::new(y1),
        Finite::new(x2),
        Finite::new(y2),
    ) else {
        panic!("a curve's control points are numbers");
    };
    Ease::Curve { x1, y1, x2, y2 }
}

fn physics_of(input: &str) -> Physics {
    match spring_of(input) {
        Spring::Physics(physics) => physics,
        Spring::Preset(preset) => panic!("expected physics, got the {preset:?} preset"),
    }
}

#[test]
fn the_presets_survive_as_presets() {
    assert_eq!(spring_of("spring"), Spring::Preset(Preset::Snappy));
    assert_eq!(spring_of("spring:snappy"), Spring::Preset(Preset::Snappy));
    assert_eq!(spring_of("spring bouncy"), Spring::Preset(Preset::Bouncy));
    assert_eq!(spring_of("SPRING:Smooth"), Spring::Preset(Preset::Smooth));
}

#[test]
fn physics_reads_in_order_or_by_name() {
    let ordered = physics(400.0, 34.0, 1.0);
    assert_eq!(physics_of("spring:400 34"), ordered);
    assert_eq!(physics_of("spring:stiffness=400:damping=34"), ordered);
    assert_eq!(physics_of("spring:400 34 2"), physics(400.0, 34.0, 2.0));
    assert_eq!(
        physics_of("spring:stiffness=400 damping=34 mass=2"),
        physics(400.0, 34.0, 2.0)
    );
}

#[test]
fn the_design_pair_resolves_to_critical_damping_at_bounce_zero() {
    let physics = physics_of("spring:duration=1");
    assert!((physics.stiffness.get() - TAU * TAU).abs() < 1e-3);
    assert!((physics.damping.get() - 2.0 * TAU).abs() < 1e-3);
    assert_eq!(physics.mass, 1.0);
}

#[test]
fn a_full_bounce_is_undamped_and_a_half_bounce_is_half_damped() {
    assert_eq!(physics_of("spring:bounce=1:duration=0.5").damping, 0.0);
    let half = physics_of("spring:bounce=0.5:duration=0.5");
    assert!(
        (half.damping.get() - TAU / 0.5).abs() < 1e-3,
        "damping = 2·0.5·ω"
    );
}

#[test]
fn timed_reads_a_curve_and_a_duration_in_either_order() {
    assert_eq!(timed_of("ease-out 300ms"), (0.3, Ease::OutCubic));
    assert_eq!(timed_of("0.3s linear"), (0.3, Ease::Linear));
    assert_eq!(timed_of("250ms"), (0.25, Ease::OutCubic));
    assert_eq!(timed_of("linear"), (DEFAULT_DURATION.get(), Ease::Linear));
    assert_eq!(timed_of("in-out-quint 0.2s"), (0.2, Ease::InOutQuint));
}

#[test]
fn a_cubic_bezier_is_one_token_whatever_the_spaces_inside() {
    let curve = curve(0.4, 0.0, 0.2, 1.0);
    assert_eq!(timed_of("cubic-bezier(0.4, 0, 0.2, 1) 250ms"), (0.25, curve));
    assert_eq!(
        timed_of("cubic-bezier(0.4,0,0.2,1)"),
        (DEFAULT_DURATION.get(), curve)
    );
}

#[test]
fn the_two_ways_to_state_one_spring_are_refused_together() {
    assert!(parse("spring:snappy:damping=40").is_err(), "a retuned preset");
    assert!(
        parse("spring:bounce=0.4:stiffness=400").is_err(),
        "design and physics"
    );
    assert!(parse("spring:400 34:mass=2").is_err(), "ordered and named");
    assert!(
        parse("spring:stiffness=400:damping=34:damping=30").is_err(),
        "one key twice"
    );
    assert!(parse("spring:bounce=2").is_err(), "bounce is a fraction");
    assert!(parse("spring:duration=0").is_err(), "a period is positive");
    assert!(parse("spring:stiffness=-1:damping=4").is_err(), "negative");
    assert!(parse("springy").is_err(), "not a spring");
    assert!(parse("nope").is_err(), "not a curve");
    assert!(parse("").is_err(), "empty names the vocabulary");
}

#[test]
fn an_error_names_the_offset_it_stopped_at() {
    let error = parse("spring:stiffness=400:wat=1").unwrap_err();
    assert_eq!(error.at(), 21, "`wat=` starts at byte 21");
    assert!(error.message().contains("wat"), "{}", error.message());
    let mixed = parse("spring:stiffness=400:damping=34:snappy").unwrap_err();
    assert_eq!(mixed.at(), 7, "the parameters start at byte 7");
}

#[test]
fn ease_aliases_are_the_same_curve() {
    assert_eq!(Ease::parse("ease-out"), Some(Ease::OutCubic));
    assert_eq!(Ease::parse("Out_Cubic"), Some(Ease::OutCubic));
    assert_eq!(Ease::parse("expo"), Some(Ease::OutExpo));
    assert_eq!(Ease::parse(""), Some(Ease::OutCubic), "the empty word");
    assert_eq!(
        Ease::parse("cubic-bezier(0.4, 0, 0.2)"),
        None,
        "three numbers is not a curve"
    );
}

/// The step count is a whole number of steps and the back family is spelled, both by
/// name. `n` is a `Finite`, not a `f32`: a quantiser with a fractional step count has no
/// step to hold, so the grammar refuses the word rather than rounding it at the call site.
#[test]
fn a_step_curve_takes_a_whole_count_and_the_back_family_is_named() {
    assert_eq!(Ease::parse("steps(5)"), Some(Ease::Steps { count: 5 }));
    assert_eq!(Ease::parse("Steps(12)"), Some(Ease::Steps { count: 12 }));

    assert_eq!(Ease::parse("in-back"), Some(Ease::InBack));
    assert_eq!(Ease::parse("out_back"), Some(Ease::OutBack), "`_` reads as `-`");
    assert_eq!(Ease::parse("inoutback"), Some(Ease::InOutBack));

    assert_eq!(Ease::parse("steps(0)"), None, "zero steps does not quantise");
    assert_eq!(Ease::parse("steps(2.5)"), None, "a step count is whole");
    assert_eq!(Ease::parse("steps()"), None, "a step count is required");
}

/// A spring is an integrator, and a non-finite parameter is a frame that never
/// settles: the position goes to `NaN` on the first step and the node repaints
/// forever. `check` used to test inequalities only, which `NaN` passes — the
/// parameters are now numbers by type, and a period small enough to overflow the
/// arithmetic is refused rather than producing `inf` stiffness.
#[test]
fn a_non_finite_spring_parameter_is_refused() {
    for declaration in [
        "spring:stiffness=inf:damping=34",
        "spring:stiffness=400:damping=nan",
        "spring:400 34 inf",
        "spring:bounce=nan",
        "spring:duration=nan",
        "spring:duration=inf",
        "spring:bounce=0.4:duration=1e-45",
    ] {
        assert!(parse(declaration).is_err(), "`{declaration}` is no spring");
    }
    // The two doors a non-finite number arrives by: named and in order.
    let named = parse("spring:stiffness=inf:damping=34").expect_err("inf stiffness");
    assert!(named.message().contains("needs a number"), "{named}");
    let ordered = parse("spring:400 34 inf").expect_err("inf mass");
    assert!(ordered.message().contains("not a spring parameter"), "{ordered}");
    // A period small enough to overflow the design pair's arithmetic is refused
    // by the same door, rather than producing an `inf` stiffness.
    let overflow = parse("spring:bounce=0.4:duration=1e-45").expect_err("an overflowing period");
    assert!(overflow.message().contains("finite"), "{overflow}");
}

/// A duration that is not a number never elapses, so the timed branch refuses it
/// instead of handing a `NaN` to the clock.
#[test]
fn a_non_finite_duration_is_refused() {
    for declaration in ["infms", "NaNs", "nan", "1e40ms"] {
        assert!(parse(declaration).is_err(), "`{declaration}`");
    }
}
