// Single responsibility: Tests for the axis vocabulary — a name, the store it resolves in, and the shared handle.

#[cfg(test)]
mod axis_tests {
    use super::super::axis::{
        declares, position, Axes, AxisKind, AxisSpec, HasAxes, DISABLED, FOCUSED, HOVERED, PRESSED,
    };

    const GROUP: &[AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED];

    /// An app's own name, which the engine never writes — the case the closed vocabulary refused.
    const OPEN: AxisSpec = AxisSpec {
        name: "open",
        kind: AxisKind::Momentary,
        default: None,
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
        assert!(
            !axes.has("hovered"),
            "one name set says nothing about another"
        );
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
        assert!(axes.write_flag("hovered", true), "clear to set is a change");
        assert!(!axes.write_flag("hovered", true), "set to set is not");
        assert!(axes.write_flag("hovered", false));
    }

    #[test]
    fn an_undeclared_name_is_ignored_by_every_writer() {
        // The compile-time `declares` assertion is what refuses a name a tag does not publish; a
        // runtime writer that slips past it (a router writing `hovered` on a custom group) must be
        // inert, not a panic and not a phantom axis.
        let axes = Axes::declaring(&[OPEN]);
        assert!(!axes.write_flag("hovered", true));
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
        assert!(
            axes.has("open"),
            "a source is not overridden by a stored value"
        );
    }

    #[test]
    fn a_typed_axis_reads_its_own_type() {
        // An axis is whatever the component says it is: `progress` is an `f32`, and the boolean
        // form of the same name is simply "not a flag", not a coercion.
        const PROGRESS: AxisSpec = AxisSpec {
            name: "progress",
            kind: AxisKind::Momentary,
            default: None,
        };
        let axes = Axes::declaring(&[PROGRESS]);
        axes.publish("progress", || 0.42_f32);
        assert_eq!(axes.axis::<f32>("progress").get(), 0.42);
        assert!(!axes.has("progress"), "a float is not a flag");
        assert_eq!(
            axes.read::<u32>("progress"),
            None,
            "a read of the wrong type is nothing, not a reinterpretation"
        );
        assert_eq!(axes.kind("progress"), Some(AxisKind::Momentary));
    }

    #[test]
    fn a_written_value_is_read_back_by_its_type() {
        const COUNT: AxisSpec = AxisSpec {
            name: "count",
            kind: AxisKind::Selection,
            default: None,
        };
        let axes = Axes::declaring(&[COUNT]);
        assert!(!axes.axis::<usize>("count").is_bound());
        axes.write("count", 3_usize);
        assert_eq!(axes.axis::<usize>("count").get(), 3);
        assert_eq!(
            axes.axis::<usize>("count").get_or(9),
            3,
            "`get_or` is the fallback, not an override"
        );
    }

    #[test]
    #[should_panic(expected = "axis `@progress` has no value of type")]
    fn an_unbound_axis_names_itself_and_its_type() {
        const PROGRESS: AxisSpec = AxisSpec {
            name: "progress",
            kind: AxisKind::Momentary,
            default: None,
        };
        let axes = Axes::declaring(&[PROGRESS]);
        // `false`/`0.0` here would be a plausible lie: the declaration promised a value.
        let _ = axes.axis::<f32>("progress").get();
    }

    #[test]
    fn a_reader_edge_dies_with_its_reader() {
        // The edge is discovered by reading: a store resolving a published source sits on the resolve
        // stack, and a store read underneath it registers it as a dependent. That edge is *weak* —
        // a long-lived box read by a stream of short-lived ones would otherwise keep every one of
        // their stores alive for the life of the page.
        const METER: &[AxisSpec] = &[HOVERED];
        let source = Axes::declaring(METER);
        let reader_node = super::super::super::tree::NodeId::new(1, 1);
        {
            let reader = Axes::declaring(METER);
            reader.install(reader_node);
            reader.publish("hovered", {
                let source = source.clone();
                move || source.has("hovered")
            });
            assert!(
                !reader.has("hovered"),
                "the published source is read lazily"
            );
            assert_eq!(
                source.watched_nodes(),
                vec![reader_node],
                "the read registered the reader, so a write reaches the node that consumes it"
            );
            // The edge is weak: dropping the reader leaves nothing behind but a dead reference, which
            // the next write sweeps.
            drop(reader);
        }
        source.set("hovered");
        assert!(
            source.watched_nodes().is_empty(),
            "a dropped reader leaves no edge behind"
        );
    }

    #[test]
    fn the_snapshot_is_the_declaration_order() {
        let axes = Axes::declaring(&[HOVERED, OPEN]);
        axes.set("open");
        assert_eq!(axes.snapshot(), vec![("hovered", false), ("open", true)]);
    }
}
