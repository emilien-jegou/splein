// Responsibility: The frame's execution plan as one representation: nodes, versioned resources, and the region each touches.

mod dump;
mod node;
mod plan;
mod resource;
#[cfg(test)]
mod tests;

mod imports {
    pub(super) use riode::foundation::ResolvedRect;
    pub(super) use riode_primitives::GroupPhase;
}

use self::imports::*;

pub(crate) use dump::dump;
pub(crate) use node::{Node, NodeKind, Read, Write};
pub(crate) use plan::{Census, ChainRecord, FramePlan};
pub(crate) use resource::{Format, ResourceId, ResourceSpec, Role, Version};
