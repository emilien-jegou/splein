// Single responsibility: Tests for the axis vocabulary — name lookup, the mask, and the shared handle.

#[cfg(test)]
mod axis_tests {
    use super::super::axis::{
        bit, declares, Axes, AxisMask, AxisSpec, HasAxes, DISABLED, FOCUSED, HOVERED, PRESSED,
    };

    const GROUP: &[AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED];

    struct Bare;

    impl HasAxes for Bare {}

    #[test]
    fn a_declared_name_resolves_to_its_position() {
        assert!(declares(GROUP, "hovered"));
        assert_eq!(bit(GROUP, "hovered"), 0);
        assert_eq!(bit(GROUP, "pressed"), 1);
        assert_eq!(bit(GROUP, "focused"), 2);
        assert_eq!(bit(GROUP, "disabled"), 3);
    }

    #[test]
    fn an_undeclared_name_is_not_declared() {
        assert!(!declares(GROUP, "toto"));
        // A near miss must not resolve: the comparison is whole-name.
        assert!(!declares(GROUP, "hover"));
        assert!(!declares(GROUP, ""));
    }

    #[test]
    #[should_panic(expected = "axis bit requested for an undeclared")]
    fn asking_for_the_bit_of_an_undeclared_name_panics() {
        bit(GROUP, "toto");
    }

    #[test]
    fn a_tag_with_no_axes_declares_nothing() {
        assert!(Bare::AXES.is_empty());
        assert!(!declares(Bare::AXES, "hovered"));
    }

    #[test]
    fn the_mask_sets_and_clears_one_bit_at_a_time() {
        let mut mask = AxisMask::EMPTY;
        assert!(!mask.has(1));
        mask.insert(1);
        mask.insert(3);
        assert!(mask.has(1));
        assert!(mask.has(3));
        assert!(!mask.has(2));
        mask.remove(1);
        assert!(!mask.has(1));
        assert!(mask.has(3), "clearing one axis leaves its neighbours");
        assert_eq!(mask.bits(), 0b1000);
    }

    #[test]
    fn a_cloned_handle_reads_the_writes_of_its_original() {
        let writer = Axes::new();
        let reader = writer.clone();
        assert!(!reader.has(0));
        writer.set(0);
        assert!(reader.has(0), "the condition and the router share one cell");
        writer.clear(0);
        assert!(!reader.has(0));
    }
}
