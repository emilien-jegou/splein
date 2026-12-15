// Single responsibility: Tests for the layout offset — the FLIP a moved box is drawn at, and its
// snap to exactly zero.

#[cfg(test)]
mod layout_motion_tests {
    use super::super::super::foundation::ResolvedRect;
    use super::super::super::tree::{LayoutNode, NodeKind, SlotPhase, TreeArena};
    use super::super::layout_motion::{rest_threshold, run_layout_motion, LayoutOffset};

    fn a_box(rect: ResolvedRect) -> LayoutNode {
        let mut node = LayoutNode::new(NodeKind::Group);
        node.resolved_rect = rect;
        node
    }

    /// The whole point of the snap: a spring integrates towards a tolerance, so
    /// it must be told when to stop. A box that stops at 0.004px is a box that
    /// never arrives and a frame that never goes idle.
    #[test]
    fn a_glide_lands_on_exactly_zero() {
        let mut offset = LayoutOffset::new(64.0, -12.0);
        // A second of 60fps frames is far more than a snappy spring needs.
        let mut frames = 0;
        let mut settled = false;
        while frames < 120 && !settled {
            settled = offset.advance(1.0 / 60.0, rest_threshold(1.0));
            frames += 1;
        }

        assert!(settled, "the spring must terminate");
        assert_eq!(offset.x.position, 0.0);
        assert_eq!(offset.y.position, 0.0);
        assert_eq!(offset.x.velocity, 0.0);
        assert!(offset.is_zero());
        // Not merely close: a residue is a row that is never quite in its slot.
        assert!(frames < 120, "an idling spring would damage forever");
    }

    /// Seeding folds in, it does not replace: a box moved again while already
    /// gliding continues from where it is instead of teleporting home first.
    #[test]
    fn a_second_move_folds_into_the_one_in_flight() {
        let mut offset = LayoutOffset::new(30.0, 0.0);
        offset.seed(-10.0, 4.0);

        assert_eq!(offset.offset().x, 20.0);
        assert_eq!(offset.offset().y, 4.0);
    }

    /// A fractional scale is the case a "close enough" threshold gets wrong: at
    /// 1.25× the threshold is 0.4 device px, and a box that stops there leaves a
    /// residue the next frame has to repaint. The glide must reach exactly zero,
    /// which is what makes the frame go idle.
    #[test]
    fn a_fractional_scale_glide_lands_on_exactly_zero() {
        assert_eq!(rest_threshold(1.25), 0.4);
        let mut offset = LayoutOffset::new(37.5, -8.25);
        let mut frames = 0;
        let mut settled = false;
        while frames < 120 && !settled {
            settled = offset.advance(1.0 / 60.0, rest_threshold(1.25));
            frames += 1;
        }

        assert!(settled, "a 1.25x glide must terminate");
        assert_eq!(offset.x.position, 0.0, "no residue at a fractional scale");
        assert_eq!(offset.y.position, 0.0);
        assert!(offset.is_zero());
    }

    /// Half a device pixel: the threshold is a *screen* fact, so it shrinks as
    /// the scale factor grows.
    #[test]
    fn the_rest_threshold_follows_the_scale_factor() {
        assert_eq!(rest_threshold(1.0), 0.5);
        assert_eq!(rest_threshold(2.0), 0.25);
        // A degenerate scale must not divide the threshold to zero, which would
        // make every offset settle instantly.
        assert_eq!(rest_threshold(f32::NAN), 0.5);
    }

    /// Requirement (d): with nothing in flight, the box's placement is its
    /// layout rect untouched — no addition performed, so a still tree compiles
    /// bit-identically to a build without the builtin.
    #[test]
    fn a_still_box_is_placed_by_its_layout_rect() {
        let rect = ResolvedRect::builder()
            .x(12.5)
            .y(4.25)
            .width(100.0)
            .height(40.0)
            .build();
        let node = a_box(rect);

        assert_eq!(node.painted_rect(), rect);
    }

    /// A gliding box is drawn where it came from, not where layout put it.
    #[test]
    fn a_gliding_box_is_placed_by_its_offset() {
        let mut node = a_box(
            ResolvedRect::builder()
                .x(100.0)
                .y(50.0)
                .width(20.0)
                .height(20.0)
                .build(),
        );
        node.layout_offset = Some(LayoutOffset::new(-40.0, 8.0));

        let painted = node.painted_rect();

        assert_eq!(painted.x, 60.0);
        assert_eq!(painted.y, 58.0);
        // The size is layout's, always: the offset moves the box, it never
        // resizes it.
        assert_eq!(painted.width, 20.0);
        assert_eq!(painted.height, 20.0);
    }

    /// The step retires an arrived box: the offset is dropped (so the placement
    /// is exactly layout's again) and the frame loop stops being asked for more.
    #[test]
    fn the_step_retires_a_box_that_has_arrived() {
        let mut arena = TreeArena::new();
        let id = arena.insert(a_box(ResolvedRect::ZERO));
        arena.set_layout_offset(id, Some(LayoutOffset::new(20.0, 0.0)));

        let mut in_flight = usize::MAX;
        let mut frames = 0;
        while in_flight != 0 && frames < 120 {
            in_flight = run_layout_motion(&mut arena, 1.0 / 60.0, 1.0);
            frames += 1;
        }

        assert_eq!(in_flight, 0);
        assert!(!arena.has_layout_motion());
        assert!(arena.get(id).layout_offset.is_none());
        assert_eq!(arena.get(id).painted_rect(), arena.get(id).resolved_rect);
    }

    /// A box that moved twice in one layout pass seeded twice. The seeds
    /// telescope into one displacement; the step must still advance it once, or
    /// a boundary re-layout would double the box's speed.
    #[test]
    fn a_box_that_seeded_twice_is_advanced_once() {
        let mut arena = TreeArena::new();
        let id = arena.insert(a_box(ResolvedRect::ZERO));
        arena.set_layout_offset(id, Some(LayoutOffset::new(16.0, 0.0)));
        // Two seeds in one pass telescope into one displacement on the offset, so the phase walk
        // hands the box out once — there is no entry to duplicate.
        arena
            .get_mut(id)
            .layout_offset
            .as_mut()
            .expect("moving")
            .seed(4.0, 0.0);

        assert_eq!(run_layout_motion(&mut arena, 1.0 / 60.0, 1.0), 1);
        assert_eq!(arena.nodes_in_phase(SlotPhase::Moving).len(), 1);
    }

    /// A viewport resize is not an arrangement change: whatever is in flight
    /// lands at once, because gliding through a resize smears the layout across
    /// the window.
    #[test]
    fn a_viewport_resize_lands_everything() {
        let mut arena = TreeArena::new();
        let id = arena.insert(a_box(ResolvedRect::ZERO));
        arena.set_layout_offset(id, Some(LayoutOffset::new(20.0, 20.0)));
        arena.note_viewport_resize();

        assert_eq!(run_layout_motion(&mut arena, 1.0 / 60.0, 1.0), 0);
        assert!(arena.get(id).layout_offset.is_none());
    }

    /// The builtin is off unless the app asks for it: moving a box seeds
    /// nothing, which is the state every existing test and app runs in.
    #[test]
    fn seeding_is_off_by_default() {
        let mut arena = TreeArena::new();
        let id = arena.insert(a_box(
            ResolvedRect::builder()
                .x(10.0)
                .y(0.0)
                .width(20.0)
                .height(20.0)
                .build(),
        ));

        arena.seed_layout_offset(id, -10.0, 0.0);

        assert!(arena.get(id).layout_offset.is_none());
        assert!(!arena.has_layout_motion());
    }
}
