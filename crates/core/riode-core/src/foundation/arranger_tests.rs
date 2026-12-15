// Responsibility: Probes for the arranger contract — identity, the default measure, and the room a rule is handed.

use super::*;

/// A rule that puts every child on one line, `step` px apart — the smallest useful arranger, and the
/// one a probe reads the plumbing through.
struct Line {
    step: f32,
}

impl Arranger for Line {
    fn name(&self) -> &'static str {
        "line"
    }

    fn arrange(&self, _room: Room, children: &[ChildBox]) -> Vec<ResolvedRect> {
        children
            .iter()
            .enumerate()
            .map(|(index, child)| {
                let outer = child.outer();
                ResolvedRect::builder()
                    .x(index as f32 * self.step)
                    .y(0.0)
                    .width(outer.width)
                    .height(outer.height)
                    .build()
            })
            .collect()
    }
}

fn child(width: f32, height: f32) -> ChildBox {
    ChildBox {
        size: Room::new(width, height),
        margin: Margin::default(),
    }
}

#[test]
fn the_default_measure_is_the_bounding_box_of_the_children() {
    let line = Line { step: 40.0 };
    let room = line.measure(
        Room::new(400.0, 400.0),
        &[child(30.0, 10.0), child(20.0, 60.0)],
    );
    assert_eq!(
        room,
        Room::new(30.0, 60.0),
        "the widest and the tallest, not the sum: an arrangement may overlap its children"
    );
}

#[test]
fn a_child_reports_its_outer_box_and_where_its_margins_push_it() {
    let mut boxed = child(30.0, 10.0);
    // `sides(top, right, bottom, left)`.
    boxed.margin = Margin::sides()
        .top(6.0)
        .right(2.0)
        .bottom(8.0)
        .left(4.0)
        .call();
    assert_eq!(boxed.outer(), Room::new(36.0, 24.0));
    assert_eq!(boxed.margin_origin(), (4.0, 6.0));
}

#[test]
fn two_arrangers_are_equal_only_when_they_are_the_same_rule() {
    let one = ArrangerRef::new(Line { step: 40.0 });
    let same = one.clone();
    let other = ArrangerRef::new(Line { step: 40.0 });
    assert_eq!(
        one, same,
        "a clone is the same rule, which is what a rebuild of one box sees"
    );
    assert_ne!(
        one, other,
        "equal fields are still two rules; comparing by value would freeze a stateful arranger"
    );
}

#[test]
fn a_rule_is_reachable_behind_the_shared_handle() {
    let arranger = ArrangerRef::new(Line { step: 40.0 });
    assert_eq!(arranger.name(), "line");
    assert_eq!(format!("{arranger:?}"), "ArrangerRef(\"line\")");
    let rects = arranger.arrange(
        Room::new(100.0, 100.0),
        &[child(10.0, 10.0), child(10.0, 10.0)],
    );
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[1].x, 40.0);
}

#[test]
fn an_unbounded_room_says_so() {
    let unbounded = Room::new(f32::INFINITY, 200.0);
    assert!(unbounded.is_unbounded());
    assert!(!Room::new(200.0, 200.0).is_unbounded());
}
