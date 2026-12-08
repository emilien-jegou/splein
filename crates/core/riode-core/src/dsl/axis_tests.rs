// Single responsibility: Tests for the axis vocabulary — a name, the store it resolves in, and the shared handle.

#[cfg(test)]
mod axis_tests {
    use super::super::axis::{
        declares, position, AxisKind, Axes, AxisSpec, HasAxes, DISABLED, FOCUSED, HOVERED, PRESSED,
    };

    const GROUP: &[AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED];

    /// An app's own name, which the engine never writes — the case the closed vocabulary refused.
    const OPEN: AxisSpec = AxisSpec {
        name: "open",
        kind: AxisKind::Momentary,
    };

    struct Bare;

    impl HasAxes for Bare {}

    #[test]
    fn a_declared_name_resolves() {
        assert!(declares(GROUP, "hovered"));
        assert_eq!(position(GROUP, "hovered"), Some(0));
        assert_eq!(position(GROUP, "disabled"), Some(3));
    }

    #[test]
    fn an_undeclared_name_is_not_declared() {
        assert!(!declares(GROUP, "toto"));
        // A near miss must not resolve: the comparison is whole-name.
        assert!(!declares(GROUP, "hover"));
        assert!(!declares(GROUP, ""));
    }

    #[test]
    fn a_tag_with_no_axes_declares_nothing() {
        assert!(Bare::AXES.is_empty());
        assert!(!declares(Bare::AXES, "hovered"));
    }

    #[test]
    fn a_name_beside_the_engine_five_is_one_more_name() {
        // The point of dropping the bit index: `open` is not bit 4 of a mask, it is a name the
        // handle carries, so the fifth engine name and an app's own cannot collide by position.
        let axes = Axes::declaring(&[HOVERED, OPEN]);
        assert!(axes.declares("open"));
        assert!(!axes.has("open"));
        axes.set("open");
        assert!(axes.has("open"));
        assert!(!axes.has("hovered"), "one name set says nothing about another");
    }

    #[test]
    fn a_cloned_handle_reads_the_writes_of_its_original() {
        let writer = Axes::declaring(GROUP);
        let reader = writer.clone();
        assert!(!reader.has("hovered"));
        writer.set("hovered");
        assert!(
            reader.has("hovered"),
            "the condition and the router share one cell"
        );
        writer.clear("hovered");
        assert!(!reader.has("hovered"));
    }

    #[test]
    fn a_write_answers_whether_it_changed_anything() {
        let axes = Axes::declaring(GROUP);
        assert!(axes.write("hovered", true), "clear to set is a change");
        assert!(!axes.write("hovered", true), "set to set is not");
        assert!(axes.write("hovered", false));
    }

    #[test]
    fn an_undeclared_name_is_ignored_by_every_writer() {
        // The compile-time `declares` assertion is what refuses a name a tag does not publish; a
        // runtime writer that slips past it (a router writing `hovered` on a custom group) must be
        // inert, not a panic and not a phantom axis.
        let axes = Axes::declaring(&[OPEN]);
        assert!(!axes.write("hovered", true));
        assert!(!axes.has("hovered"));
    }

    #[test]
    fn a_published_source_wins_over_the_stored_value() {
        // `expose!(open = is_open)`: the axis is whatever the source reads, and the stored value is
        // the fallback for an axis nothing publishes.
        let axes = Axes::declaring(&[OPEN]);
        let published = std::rc::Rc::new(std::cell::Cell::new(false));
        let read = std::rc::Rc::clone(&published);
        axes.publish("open", move || read.get());
        assert!(!axes.has("open"));
        published.set(true);
        assert!(axes.has("open"), "the read follows the source");
        axes.write("open", false);
        assert!(axes.has("open"), "a source is not overridden by a stored value");
    }

    #[test]
    fn the_snapshot_is_the_declaration_order() {
        let axes = Axes::declaring(&[HOVERED, OPEN]);
        axes.set("open");
        assert_eq!(axes.snapshot(), vec![("hovered", false), ("open", true)]);
    }
}
