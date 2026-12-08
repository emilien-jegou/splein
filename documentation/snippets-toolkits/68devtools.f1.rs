// 68Devtools.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::dsl::{AppliedProp, axis::AxisReport, component_manifest::ComponentArg};

pub struct Pg68_F1_InspectedBox {
    pub rect: ResolvedRect,          // absolute, what the outline and the pick use
    pub role: String,                // the component's type name, the key, or the kind
    pub fill: Option<Color>,         // the surface the box itself paints
    pub props: Vec<AppliedProp>,     // (ORDER, name), ties marked
    pub manifest: &'static [ComponentArg],   // the component's own arguments
    pub axes: Vec<AxisReport>,       // the state it declares, and where the value comes from
}
