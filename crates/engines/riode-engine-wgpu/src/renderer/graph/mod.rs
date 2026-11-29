// Responsibility: The frame's execution plan as one representation: nodes, versioned resources, and the region each touches.

mod dump;
mod layers;
mod liveness;
mod node;
mod plan;
mod resource;
#[cfg(test)]
#[path = "liveness_tests.rs"]
mod liveness_tests;
#[cfg(test)]
mod tests;

mod imports {
    pub(super) use riode::foundation::{LayerPaint, ResolvedRect};
    pub(super) use riode_primitives::GroupPhase;
}

use self::imports::*;

pub(crate) use dump::dump;
pub(crate) use liveness::{Census, LevelLive};
pub(crate) use node::{chain_target, BackdropRead, ChainPlan, Node, NodeKind, Read, Target, Write};
pub(crate) use plan::FramePlan;
pub(crate) use resource::{Format, ResourceId, ResourceSpec, Role, Version};
