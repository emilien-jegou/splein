// 67Accessibility.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::a11y::{ControlState, Role};
use riode::foundation::ResolvedRect;
use riode::tree::NodeId;

// the shape of one accessible box
pub struct Pg67_F1_AccessibleNode {
    pub id: NodeId,
    pub role: Option<Role>,
    pub label: Option<String>,
    pub tab_index: Option<i32>,
    pub state: ControlState,
    pub rect: ResolvedRect,
    pub children: Vec<Pg67_F1_AccessibleNode>,
}
