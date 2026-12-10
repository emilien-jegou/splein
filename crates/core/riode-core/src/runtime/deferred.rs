// Responsibility: The per-session queues of deferred node work — a box a gesture asked layout to
// forget, a field a handler asked the router to focus.

//! Both queues hold nothing but a node id, and both drains already hold the tree — so both belong to
//! the tree, not to the thread. As thread-locals, a request queued by one window resolved against
//! whichever window drained first, and a `NodeId` carries an index and a generation but no owner, so
//! "the same id" in another tree was indistinguishable from a live one in this one.
//!
//! A handle pushes its node when it is bound and does nothing when it is not: an unbound element is
//! not on screen, and both queues are facts about what is on screen rather than promises to
//! remember.

use std::cell::RefCell;
use std::rc::Rc;

use crate::tree::NodeId;

/// One deferred queue, shared between the tree that owns it and the handles that write to it.
#[derive(Clone, Default)]
pub struct DeferredNodes(Rc<RefCell<Vec<NodeId>>>);

impl DeferredNodes {
    /// An empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `node` for the next drain.
    pub fn push(&self, node: NodeId) {
        self.0.borrow_mut().push(node);
    }

    /// Takes everything queued since the last drain.
    pub fn take(&self) -> Vec<NodeId> {
        std::mem::take(&mut *self.0.borrow_mut())
    }

    /// Empties the queue. Called when the tree goes away: a session's pending work dies with it
    /// rather than being drained against whatever tree comes next.
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}
