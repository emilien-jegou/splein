// Single responsibility: Tests for the timeline position grammar and its placement in the builder.

mod position_tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::super::super::imports::*;
    use super::super::super::{Ease, Position, TimelineHandle, Transition};
    use super::super::timeline;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    fn parse(s: &str) -> Position {
        Position::parse(s).unwrap_or_else(|| panic!("`{s}` must parse as a position"))
    }

    /// Seconds are sums of `f32` offsets here, so compare within a tolerance
    /// rather than on bit equality.
    fn assert_at(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn parse_accepts_every_form_the_grammar_names() {
        assert_eq!(parse("<"), Position::PrevStart);
        assert_eq!(parse(">"), Position::PrevEnd);
        assert_eq!(parse("<-=0.3"), Position::PrevStartOffset(-0.3));
        assert_eq!(parse(">+=0.2"), Position::PrevEndOffset(0.2));
        assert_eq!(parse("-=0.3"), Position::PrevEndOffset(-0.3));
        assert_eq!(parse("+=0.2"), Position::PrevEndOffset(0.2));
        assert_eq!(parse("1.5"), Position::Seconds(1.5));
        assert_eq!(
            parse("mid"),
            Position::Label {
                name: "mid".to_string(),
                offset: 0.0
            }
        );
        assert_eq!(
            parse("mid+=0.2"),
            Position::Label {
                name: "mid".to_string(),
                offset: 0.2
            }
        );
        assert_eq!(
            parse("  <  "),
            Position::PrevStart,
            "leading and trailing space is trimmed"
        );
    }

    #[test]
    fn parse_rejects_an_offset_with_no_magnitude() {
        assert!(Position::parse("").is_none());
        assert!(Position::parse("<-").is_none());
        assert!(Position::parse("+=").is_none());
        assert!(Position::parse("-=abc").is_none());
    }

    #[test]
    fn resolve_is_relative_to_the_previous_entry() {
        let previous = Some((1.0, 0.5)); // starts at 1.0, ends at 1.5
        assert_at(parse("<").resolve(previous, &[]), 1.0);
        assert_at(parse(">").resolve(previous, &[]), 1.5);
        assert_at(parse("<-=0.3").resolve(previous, &[]), 0.7);
        assert_at(parse("-=0.3").resolve(previous, &[]), 1.2);
        assert_at(parse("1.5").resolve(previous, &[]), 1.5);
    }

    #[test]
    fn resolve_names_a_label_and_reports_the_first_entry() {
        let labels = vec![("mid".to_string(), 2.0)];
        assert_at(parse("mid").resolve(None, &labels), 2.0);
        assert_at(parse("mid+=0.2").resolve(None, &labels), 2.2);
        // With no previous entry, `<` and `>` both name the timeline start.
        assert_at(parse("<").resolve(None, &[]), 0.0);
        assert_at(parse(">").resolve(None, &[]), 0.0);
    }

    #[test]
    fn an_unknown_label_falls_back_to_the_previous_end() {
        assert_at(parse("typo").resolve(Some((1.0, 0.5)), &[]), 1.5);
        assert_at(parse("typo+=0.2").resolve(Some((1.0, 0.5)), &[]), 1.7);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn an_entry_at_the_previous_start_overlaps_instead_of_following() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cells = Rc::new(RefCell::new((0.0, 0.0)));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .then(0.0, 10.0, Transition::ease(1.0, Ease::Linear), {
                    let cells = Rc::clone(&cells);
                    move |v| cells.borrow_mut().0 = v
                })
                .at()
                .position("<")
                .from(0.0)
                .to(100.0)
                .transition(Transition::ease(1.0, Ease::Linear))
                .write({
                    let cells = Rc::clone(&cells);
                    move |v| cells.borrow_mut().1 = v
                })
                .call()
                .play()
        });
        handle.pause();
        handle.seek(0.5);
        let (fade, slide) = *cells.borrow();
        assert_eq!(fade, 5.0, "the first segment is half way");
        assert_eq!(slide, 50.0, "the second started with it, not after it");
        assert_eq!(
            handle.progress(),
            0.5,
            "two overlapping 1 s entries total 1 s"
        );
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_label_offset_places_the_entry_where_the_label_is() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle: TimelineHandle = cx.enter_keyed("tl", || {
            timeline()
                .then(0.0, 10.0, Transition::ease(1.0, Ease::Linear), |_| {})
                .label("mid")
                .at()
                .position("mid+=0.5")
                .from(0.0)
                .to(100.0)
                .transition(Transition::ease(1.0, Ease::Linear))
                .write({
                        let cell = Rc::clone(&cell);
                        move |v| *cell.borrow_mut() = v
                    })
                .call()
                .play()
        });
        handle.pause();
        // 2.5 s total: the labelled entry starts at 1.5, so 2.0 is half way
        // through it. Had the label been ignored the entry would already be
        // at its target here.
        handle.seek(0.8);
        assert_eq!(*cell.borrow(), 50.0);
        handle.seek(1.0);
        assert_eq!(*cell.borrow(), 100.0);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn nesting_uses_the_nested_rate_and_latest_ending_entry() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let nested = cx.enter_keyed("nested", || {
            timeline()
                .at().position(2.0).from(0.0).to(1.0)
                .transition(Transition::ease(1.0, Ease::Linear)).write(|_| {}).call()
                .at().position(0.0).from(0.0).to(1.0)
                .transition(Transition::ease(1.0, Ease::Linear)).write(|_| {}).call()
                .play()
        });
        nested.total_time(2.0);
        nested.pause();
        let after = Rc::new(RefCell::new(0.0));
        let outer = cx.enter_keyed("outer", || {
            timeline()
                .add(&nested, "start")
                .at()
                .position(">")
                .from(0.0)
                .to(1.0)
                .transition(Transition::ease(1.0, Ease::Linear))
                .write({
                    let after = Rc::clone(&after);
                    move |value| *after.borrow_mut() = value
                })
                .call()
                .play()
        });
        outer.pause();
        outer.seek(6.5 / 7.0);
        assert_eq!(*after.borrow(), 0.5);
    }
}
