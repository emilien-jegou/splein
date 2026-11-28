// Responsibility: The coverage a node declares to cut its own alpha with.

#![allow(clippy::arc_with_non_send_sync)] // Immutable masks are shared but evaluated on the UI thread.

use super::geo::Geo;
use super::outsets::Outsets;
use super::pass::{Needs, Pass};
use std::fmt;
use std::sync::Arc;

/// How a mask stage combines with the coverage the stages before it produced.
///
/// These are the boolean operations, expressed on coverage rather than on shapes: a mask is a
/// coverage field, so union is `max`, intersection is `min`, and subtraction is `x * (1 - y)`.
/// Doing them on the field rather than on the geometry is what lets two masks that are not
/// expressible as paths — a radial feather and a rounded box — combine at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskOp {
    /// Replace the coverage. The first stage of every mask; the identity of the others.
    Set,
    /// Either area covers: `max`.
    Union,
    /// Both areas cover: `min`.
    Intersect,
    /// This area is cut out of what came before: `x * (1 - y)`.
    Subtract,
}

/// One mask stage: a pass that writes coverage, and how it combines.
#[derive(Clone)]
pub struct MaskStage {
    pub pass: Arc<dyn Pass>,
    pub op: MaskOp,
}

/// Coverage that multiplies a node's alpha (II.10.2).
///
/// A mask is a *chain* of coverage passes, not a texture: every stage is evaluated in the same
/// fragment as the paint it masks, so a mask costs no pass, no target and no copy. That is what
/// makes it usable on a node that is not isolated at all — the case a texture-backed mask cannot
/// express without opening a layer.
///
/// Because the stages are analytic, a mask needs no dependency tracking: it reads the same
/// `ElementGeo` and `FragmentPayload` the paint does, never another node's pixels. A mask that
/// reads a sibling's *rendered output* would be a different feature, and it is the one that
/// needs the engine to carry a version across nodes (II.10.2's open half).
///
/// Feathering is coverage, not blur: a stage declares its own edge width in logical px and the
/// shared `edge_coverage` helpers turn distance into area. So `feather: 0` is a hard cut and
/// `feather: 12` is a 12 px ramp, with no sampling footprint to bound and no pyramid involved.
#[derive(Clone)]
pub struct Mask {
    stages: Arc<Vec<MaskStage>>,
}

impl Mask {
    /// A mask whose coverage is `pass`'s.
    pub fn new(pass: impl Pass + 'static) -> Self {
        Self {
            stages: Arc::new(vec![MaskStage {
                pass: Arc::new(pass),
                op: MaskOp::Set,
            }]),
        }
    }

    /// A mask that covers `pass`'s area as well.
    pub fn union(self, pass: impl Pass + 'static) -> Self {
        self.push(pass, MaskOp::Union)
    }

    /// A mask limited to where `pass` also covers.
    pub fn intersect(self, pass: impl Pass + 'static) -> Self {
        self.push(pass, MaskOp::Intersect)
    }

    /// A mask with `pass`'s area cut out of it.
    pub fn subtract(self, pass: impl Pass + 'static) -> Self {
        self.push(pass, MaskOp::Subtract)
    }

    fn push(mut self, pass: impl Pass + 'static, op: MaskOp) -> Self {
        Arc::make_mut(&mut self.stages).push(MaskStage {
            pass: Arc::new(pass),
            op,
        });
        self
    }

    pub fn stages(&self) -> &[MaskStage] {
        &self.stages
    }

    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }

    /// Whether any stage asks for a capture, which is what decides whether the phase binds one.
    pub fn needs_capture(&self) -> bool {
        self.stages
            .iter()
            .any(|stage| stage.pass.needs().backdrop.is_some())
    }

    /// The deepest blur any stage samples, in logical px, for the capture chain's depth.
    pub fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        self.stages
            .iter()
            .map(|stage| stage.pass.backdrop_sigma(geo))
            .fold(0.0, f32::max)
    }

    /// How far past the node box the mask's stages *sample*.
    ///
    /// Only the inset: a mask multiplies alpha, so it cannot paint outside the node it cuts.
    pub fn sampling_insets(&self, geo: &Geo) -> Outsets {
        self.stages
            .iter()
            .fold(Outsets::ZERO, |insets, stage| {
                insets.max(stage.pass.reach(geo).inset)
            })
    }

    /// The mask's stages as the composer's pass list.
    pub fn passes(&self) -> Vec<&dyn Pass> {
        self.stages.iter().map(|stage| &*stage.pass).collect()
    }

    /// Whether the mask's output depends on anything but its own uniforms.
    pub fn needs(&self) -> Needs {
        let mut needs = Needs::NONE;
        for stage in self.stages.iter() {
            let stage_needs = stage.pass.needs();
            needs.content |= stage_needs.content;
            needs.backdrop = needs.backdrop.or(stage_needs.backdrop);
        }
        // A mask stage may not ask to read the group's own accumulated colour: it runs inside
        // the same fragment as the paint, against a scratch payload, so there is no texture for
        // it to read.
        needs
    }
}

impl fmt::Debug for Mask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ops: Vec<MaskOp> = self.stages.iter().map(|stage| stage.op).collect();
        f.debug_struct("Mask").field("ops", &ops).finish()
    }
}

impl PartialEq for Mask {
    /// Identity of the shared stage list, like every other chain in a paint bundle: a mask is
    /// compared by what it points at, not by walking its passes.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.stages, &other.stages)
    }
}

/// The mask a phase's paint carries, when it has one.
///
/// Free function rather than a method so the composer and the runner read the mask through the
/// same door: both have to agree on whether a phase masks or not, and a second rule is how they
/// stop agreeing.
pub fn mask_of(paint: &super::layer_paint::LayerPaint, masked: bool) -> Option<&Mask> {
    paint.mask.as_ref().filter(|mask| masked && !mask.is_empty())
}
