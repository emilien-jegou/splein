// Responsibility: The typed event layer — listeners a node carries, the stream they feed, and the queue that carries emissions.

mod imports {
    #[cfg(test)]
    pub(super) use crate::tree::{LayoutNode, NodeKind};
    pub(super) use crate::input::handlers::Propagation;
    pub(super) use crate::reactive::{ReactiveRuntime, Signal};
    pub(super) use crate::tree::{NodeId, TreeArena};
}

pub(crate) mod queue;
pub(crate) mod stream;
pub(crate) mod typed;

pub(crate) use queue::{drain, emit_from};
pub use stream::EventStream;
pub(crate) use typed::{dispatch_up, TypedListeners};
