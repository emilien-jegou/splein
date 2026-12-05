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
        Mode::Timed { duration, ease } => (duration, ease),
        Mode::Spring(_) => panic!("expected a timed transition: {input}"),
    }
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
    let ordered = Physics {
        stiffness: 400.0,
        damping: 34.0,
        mass: 1.0,
    };
    assert_eq!(physics_of("spring:400 34"), ordered);
    assert_eq!(physics_of("spring:stiffness=400:damping=34"), ordered);
    assert_eq!(
        physics_of("spring:400 34 2"),
        Physics { mass: 2.0, ..ordered }
    );
    assert_eq!(
        physics_of("spring:stiffness=400 damping=34 mass=2"),
        Physics { mass: 2.0, ..ordered }
    );
}

#[test]
fn the_design_pair_resolves_to_critical_damping_at_bounce_zero() {
    let physics = physics_of("spring:duration=1");
    assert!((physics.stiffness - TAU * TAU).abs() < 1e-3);
    assert!((physics.damping - 2.0 * TAU).abs() < 1e-3);
    assert_eq!(physics.mass, 1.0);
}

#[test]
fn a_full_bounce_is_undamped_and_a_half_bounce_is_half_damped() {
    assert_eq!(physics_of("spring:bounce=1:duration=0.5").damping, 0.0);
    let half = physics_of("spring:bounce=0.5:duration=0.5");
    assert!((half.damping - TAU / 0.5).abs() < 1e-3, "damping = 2·0.5·ω");
}

#[test]
fn timed_reads_a_curve_and_a_duration_in_either_order() {
    assert_eq!(timed_of("ease-out 300ms"), (0.3, Ease::OutCubic));
    assert_eq!(timed_of("0.3s linear"), (0.3, Ease::Linear));
    assert_eq!(timed_of("250ms"), (0.25, Ease::OutCubic));
    assert_eq!(timed_of("linear"), (DEFAULT_DURATION, Ease::Linear));
    assert_eq!(timed_of("in-out-quint 0.2s"), (0.2, Ease::InOutQuint));
}

#[test]
fn a_cubic_bezier_is_one_token_whatever_the_spaces_inside() {
    let curve = Ease::Curve {
        x1: 0.4,
        y1: 0.0,
        x2: 0.2,
        y2: 1.0,
    };
    assert_eq!(timed_of("cubic-bezier(0.4, 0, 0.2, 1) 250ms"), (0.25, curve));
    assert_eq!(
        timed_of("cubic-bezier(0.4,0,0.2,1)"),
        (DEFAULT_DURATION, curve)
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
