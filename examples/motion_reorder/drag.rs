// Responsibility: Shared list state and slot measurement.

use std::rc::Rc;

use riode::dsl::ElementRef;
use riode::foundation::{Point, ResolvedRect};
use riode::prelude::*;

/// The state the gesture needs, shared by every row.
#[derive(Clone)]
pub(super) struct RowSpec {
    pub label: String,
    pub drag: Rc<Drag>,
}

impl RowSpec {
    pub(super) fn new(label: String, drag: Rc<Drag>) -> Self {
        Self { label, drag }
    }
}

pub(super) struct Drag {
    pub order: Signal<Vec<String>>,
    pub revision: Signal<u32>,
    pub held: Signal<Option<String>>,
    pub grab_dy: Signal<f32>,
    /// Pointer intent with the grab offset folded in (`pointer.y - grab_dy`).
    pub want_centre: Signal<Option<f32>>,
    /// Live raw pointer position, owned by the engine gesture.
    pub gesture_at: Signal<Option<Point>>,
    /// Paint-order high-water mark: every grab takes the next level.
    pub z_top: Signal<i32>,
    /// Handle on the list, whose children *are* the rows.
    pub list: ElementRef,
}

impl Drag {
    /// Moves a row and bumps the revision each row's FLIP watches.
    pub(super) fn move_row(&self, from: usize, to: usize) {
        if from == to {
            return;
        }
        self.order.update(|list| {
            let moved = list.remove(from);
            list.insert(to, moved);
        });
        self.revision.update(|r| *r += 1);
    }

    /// A row's current slot.
    pub(super) fn slot_of(&self, label: &str) -> usize {
        self.order
            .get()
            .iter()
            .position(|l| l == label)
            .unwrap_or(0)
    }

    /// Every row's box this frame, in slot order.
    pub(super) fn slots(&self) -> Vec<ResolvedRect> {
        self.list.child_rects()
    }

    /// The slot the pointer is asking for, by measuring rather than by arithmetic.
    pub(super) fn target_slot(&self, centre: f32) -> Option<usize> {
        self.slots()
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = (a.y + a.height * 0.5 - centre).abs();
                let db = (b.y + b.height * 0.5 - centre).abs();
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }
}
