// Responsibility: Tests — the curve value's sampling, its parse vocabulary, and the
// spellings the grammar refuses.

#[cfg(test)]
mod ease_tests {
    use super::super::ease::{Curve, Ease};
    use super::super::transition::Transition;

    fn curve(x1: f32, y1: f32, x2: f32, y2: f32) -> Ease {
        Ease::curve(Curve { x1, y1, x2, y2 })
    }

    #[test]
    fn anchors_hold_at_the_ends() {
        let e = curve(0.4, 0.0, 0.2, 1.0);
        assert_eq!(e.sample(0.0), 0.0);
        assert_eq!(e.sample(1.0), 1.0);
        assert_eq!(e.sample(-0.5), 0.0);
        assert_eq!(e.sample(1.5), 1.0);
    }

    #[test]
    fn the_material_curve_matches_its_published_anchors() {
        // CSS's `cubic-bezier(0.4, 0, 0.2, 1)`: slow start, fast middle,
        // gentle settle. At midpoint progress the curve is near 0.8.
        let mid = curve(0.4, 0.0, 0.2, 1.0).sample(0.5);
        assert!((0.68..=0.88).contains(&mid), "midpoint was {mid}");
    }

    #[test]
    fn an_overshooting_y_leaves_the_unit_interval() {
        // `cubic-bezier(0.34, 1.56, 0.64, 1)` — the material "bounce" curve.
        let e = curve(0.34, 1.56, 0.64, 1.0);
        assert!(
            e.sample(0.8) > 1.0,
            "an overshooting curve exceeds 1 before settling: {}",
            e.sample(0.8)
        );
        assert_eq!(e.sample(1.0), 1.0, "it still lands exactly");
    }

    #[test]
    fn x_clamps_but_y_does_not() {
        let clamped = curve(1.7, 0.0, 0.2, 1.0);
        assert_eq!(clamped, curve(1.0, 0.0, 0.2, 1.0));
        assert_ne!(curve(0.0, 1.7, 0.0, 1.0), curve(0.0, 1.0, 0.0, 1.0));
    }

    #[test]
    fn parse_accepts_the_css_spelling() {
        let e = Ease::parse("cubic-bezier(0.4, 0, 0.2, 1)").expect("the css spelling parses");
        assert_eq!(e, curve(0.4, 0.0, 0.2, 1.0));
        assert!(Ease::parse("cubic-bezier(0.4, 0, 0.2)").is_none(), "three numbers are not a curve");
        assert!(Ease::parse("cubic-bezier(0.4, 0, 0.2, 1, 9)").is_none(), "five numbers are not a curve");
    }

    #[test]
    fn a_transition_string_carries_a_curve_and_a_duration() {
        let t = Transition::parse("cubic-bezier(0.4, 0, 0.2, 1) 250ms").expect("curve + duration parses");
        assert_eq!(t, Transition::ease(0.25).curve(curve(0.4, 0.0, 0.2, 1.0)));
        let bare = Transition::parse("cubic-bezier(0.4, 0, 0.2, 1)").expect("a bare curve parses");
        assert_eq!(bare, Transition::ease(0.3).curve(curve(0.4, 0.0, 0.2, 1.0)));
    }

    /// A step curve holds its step and never shows a value in between.
    #[test]
    fn steps_hold_and_never_interpolate() {
        let ease = Ease::Steps(5);
        // Every sample belongs to the set {0, 0.2, 0.4, 0.6, 0.8, 1.0}: no frame shows a value the
        // step is not, which is the whole reason to quantise rather than to round at the call site.
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            let value = ease.sample(t);
            let step = (value * 5.0).round() / 5.0;
            assert!((value - step).abs() < 1e-6, "t={t} gave {value}, not a step");
        }
        assert_eq!(ease.sample(0.0), 0.0);
        assert_eq!(ease.sample(0.19), 0.0, "the first step lasts a fifth of the way");
        assert_eq!(ease.sample(0.21), 0.2);
        assert_eq!(ease.sample(1.0), 1.0, "the last step lands exactly on the target");
    }

    /// Zero steps is not a curve, and a hand-built one must not divide by zero.
    #[test]
    fn zero_steps_is_not_a_quantiser() {
        assert_eq!(Ease::Steps(0).sample(0.4), 0.4, "it degrades to linear, not to a panic");
    }

    /// The back family winds up and overshoots, and still lands exactly.
    #[test]
    fn the_back_family_anticipates_and_overshoots() {
        assert!(Ease::InBack.sample(0.2) < 0.0, "in-back winds back past the start");
        assert!(Ease::OutBack.sample(0.7) > 1.0, "out-back overshoots the target");
        for ease in [Ease::InBack, Ease::OutBack, Ease::InOutBack] {
            assert_eq!(ease.sample(0.0), 0.0, "{ease:?}");
            assert_eq!(ease.sample(1.0), 1.0, "{ease:?}");
        }
    }

    /// Both spellings reach the value type, and the whole-word parse is the only door.
    #[test]
    fn the_new_curves_parse_from_their_string_form() {
        assert_eq!(Ease::parse("steps(5)"), Some(Ease::Steps(5)));
        assert_eq!(Ease::parse("in-back"), Some(Ease::InBack));
        assert_eq!(Ease::parse("out_back"), Some(Ease::OutBack), "underscores read as hyphens");
        assert_eq!(Ease::parse("in-out-back"), Some(Ease::InOutBack));

        assert_eq!(Ease::parse("steps(0)"), None, "zero steps is not a curve");
        assert_eq!(Ease::parse("steps(2.5)"), None, "a step count is whole");
        assert_eq!(Ease::parse("steps()"), None);

        let t = Transition::parse("steps(3) 1s").expect("a stepped transition parses");
        assert_eq!(t, Transition::ease(1.0).curve(Ease::Steps(3)));
    }
}
