// Responsibility: The reorder state machine — the shared half of a
// drag-to-reorder list, fired by `on:reorder`.
//
// Extracted from the reorder demo, which had the proven algorithm: a keyed
// list whose order lives in a signal; a grab records which label is held
// and the pointer-to-slot offset; a drag publishes the pointer's slot
// intent (`want_centre`, the grab offset folded in) and, when the pointer
// asks for a different slot by *measurement* — nearest child centre, not
// arithmetic on fixed heights — moves the row and bumps a revision the
// rows' FLIP followers watch. A release clears the held and intent
// signals; displaced rows glide home through their own FLIP.
//
// What a row does with this state stays with the row: it reads `held`,
// follows `want_centre` while held, and watches `revision` to flip. The
// machine owns only the arrangement.

use std::cell::RefCell;
use std::rc::Rc;

use super::element_ref::ElementRef;
use super::imports::*;

/// One reorder move, for `on:reorder`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ReorderMove {
    /// The slot the row left.
    pub from: usize,
    /// The slot the row took.
    pub to: usize,
}

type ReorderCallback = Rc<dyn Fn(ReorderMove)>;

/// The shared state of one reorderable list.
pub struct ReorderState {
    /// The row order; the list is keyed by these.
    pub order: Signal<Vec<String>>,
    /// Bumped on every move — the FLIP trigger for the displaced rows.
    pub revision: Signal<u32>,
    /// The label currently held, if any.
    pub held: Signal<Option<String>>,
    /// Pointer slot intent in list coordinates, grab offset folded in.
    pub want_centre: Signal<Option<f32>>,
    /// The list container, whose child rects are the slots.
    pub list: ElementRef,
    /// `on:reorder` subscribers.
    subscribers: RefCell<Vec<ReorderCallback>>,
}

impl ReorderState {
    /// Builds the machine; `order` seeds the list.
    pub fn new(list: ElementRef, order: Signal<Vec<String>>) -> Rc<Self> {
        Rc::new(Self {
            order,
            revision: Signal::new(list.runtime(), 0),
            held: Signal::new(list.runtime(), None),
            want_centre: Signal::new(list.runtime(), None),
            list,
            subscribers: RefCell::new(Vec::new()),
        })
    }

    /// Subscribes to `on:reorder`. Fires after the order commits.
    pub fn on_reorder(&self, f: impl Fn(ReorderMove) + 'static) {
        self.subscribers.borrow_mut().push(Rc::new(f));
    }

    /// A label's current slot.
    pub fn slot_of(&self, label: &str) -> usize {
        self.order
            .get()
            .iter()
            .position(|l| l == label)
            .unwrap_or(0)
    }

    /// Every row's box this frame, in slot order.
    pub fn slots(&self) -> Vec<ResolvedRect> {
        self.list.child_rects()
    }

    /// The slot the pointer asks for, by measuring: the slot whose child's
    /// centre is nearest the pointer. `None` when the list has no laid-out
    /// children yet.
    pub fn target_slot(&self, centre: f32) -> Option<usize> {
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

    /// A grab: marks the label held and records where the pointer sits in
    /// slot coordinates (`want_centre`).
    pub fn grab(&self, label: &str) {
        let slot = self.slots().get(self.slot_of(label)).cloned();
        if let Some(rect) = slot {
            self.held.set(Some(label.to_string()));
            self.want_centre.set(Some(rect.y + rect.height * 0.5));
        }
    }

    /// A drag step: publishes the pointer's slot intent and moves the held
    /// row when the pointer asks for a different slot.
    pub fn drag(&self, label: &str, centre: f32) {
        self.want_centre.set(Some(centre));
        let from = self.slot_of(label);
        if let Some(to) = self.target_slot(centre) {
            self.move_row(from, to);
        }
    }

    /// A release: nothing is held, no slot intent.
    pub fn release(&self) {
        self.held.set(None);
        self.want_centre.set(None);
    }

    /// Moves the row at `label` by `delta` slots — the keyboard half of a
    /// reorder, where there is no pointer to measure against.
    ///
    /// A pointer reorder asks which slot's centre is nearest the pointer; a key
    /// press has no position, so the answer is arithmetic on the current slot,
    /// clamped to the list. The move commits through the same door as a drag, so
    /// `on:reorder`, the revision bump and the displaced rows' FLIP are
    /// identical — a keyboard reorder is the same reorder with a different
    /// question behind it.
    ///
    /// `None` when the label is not in the list, or when the clamp lands on the
    /// slot it already occupies.
    pub fn nudge(&self, label: &str, delta: isize) -> Option<ReorderMove> {
        let from = self.order.get().iter().position(|l| l == label)?;
        // `cast_signed`/`cast_unsigned` and not `as`: the index arithmetic is
        // signed on purpose (a row can be nudged either way), and the clamp is
        // what puts it back in range before the sign goes away again.
        let last = self.order.get().len().saturating_sub(1).cast_signed();
        let to = (from.cast_signed() + delta).clamp(0, last).cast_unsigned();
        self.move_row(from, to)
    }

    /// Moves a row and bumps the revision; a same-slot move is a no-op and
    /// answers `None`.
    pub fn move_row(&self, from: usize, to: usize) -> Option<ReorderMove> {
        if from == to {
            return None;
        }
        self.order.update(|list| {
            let moved = list.remove(from);
            list.insert(to, moved);
        });
        self.revision.update(|r| *r += 1);
        let subscribers = self.subscribers.borrow().clone();
        let reported = ReorderMove { from, to };
        for f in subscribers {
            f(reported);
        }
        Some(reported)
    }
}
