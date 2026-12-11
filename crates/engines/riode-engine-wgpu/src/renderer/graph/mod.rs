// Responsibility: The frame's execution plan as one representation: nodes, versioned resources, and the region each touches.

mod alias;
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
#[path = "alias_tests.rs"]
mod alias_tests;
#[cfg(test)]
#[path = "cse_tests.rs"]
mod cse_tests;
#[cfg(test)]
mod tests;

mod imports {
    pub(super) use crate::counts;
    pub(super) use crate::texel::{self, Rounding};
    pub(super) use riode_core::foundation::{LayerPaint, ResolvedRect};
    pub(super) use crate::renderer::scene_pass::CAPTURE_CLASS;
    pub(super) use riode_render_contract::GroupPhase;
}

use self::imports::*;

pub(crate) use dump::dump;
pub(crate) use liveness::{Census, LevelLive};
pub(crate) use node::{chain_target, BackdropRead, ChainPlan, Node, NodeKind, Read, Target, Write};
pub(crate) use plan::FramePlan;
pub(crate) use resource::{Format, ResourceId, ResourceSpec, Role, Version};
