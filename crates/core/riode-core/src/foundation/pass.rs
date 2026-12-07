// Responsibility: The `Pass` contract and the `Chain` container shared by every paint phase.

#![allow(clippy::arc_with_non_send_sync)] // Immutable chains are shared but evaluated on the UI thread.

use super::blend::BlendMode;
use super::color::Color;
use super::geo::Geo;
use super::outsets::Outsets;

/// What a pass may read beyond its own inputs.
///
/// The colour of the passes before it in the same group is not a *need*: it arrives as
/// `payload.color` and ordering inside a group is guaranteed by construction. A need is
/// something that requires a texture to exist before the group runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    /// The layer's own content texture (children painted so far, or the node's backdrop).
    pub content: bool,
    /// The parent's capture, and the blur depth this pass samples out of its pyramid.
    pub backdrop: Option<Backdrop>,
    /// Whether the pass must read the colour of the passes before it *as a texture*
    /// (neighbourhood access), which forces its group to be closed and materialised first.
    /// Sampling the backdrop does not set this: the capture already exists.
    pub isolate: bool,
}

impl Needs {
    pub const NONE: Self = Self {
        content: false,
        backdrop: None,
        isolate: false,
    };
    pub const CONTENT: Self = Self {
        content: true,
        backdrop: None,
        isolate: false,
    };

    /// Needs the parent capture, blurred by `sigma` logical px, plus optionally the sharp level.
    /// Stable bit signature, for composition cache keys.
    pub const fn bits(&self) -> u8 {
        (self.content as u8) | ((self.isolate as u8) << 1) | ((self.backdrop.is_some() as u8) << 2)
    }

    pub const fn backdrop(sharp: bool) -> Self {
        Self {
            content: false,
            backdrop: Some(Backdrop { sharp }),
            isolate: false,
        }
    }
}

/// Which levels of the capture a pass reads.
///
/// The *depth* is not here: a blur radius is usually a fraction of the element
/// (`minDimension * 0.5` and friends), so it can only be resolved against a `Geo`. It is
/// [`Pass::backdrop_sigma`], asked per frame. This type answers only "which capture", which
/// is a property of the shader and does not change between frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    /// Whether level 0 (the sharp capture) is read as well as the blurred levels.
    pub sharp: bool,
}

/// How far a pass reaches beyond its node box.
///
/// Two audiences, deliberately separate: `inset` is how far the pass *samples* (it grows the
/// capture region), `outset` is how far it *paints* (it grows the layer region, the draw
/// quads, the scissor, the clip and the damage rect). A lens samples 40 px out and paints
/// nothing out; a shadow samples nothing and paints 26 px out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    pub inset: Outsets,
    pub outset: Outsets,
}

impl Reach {
    pub const ZERO: Self = Self {
        inset: Outsets::ZERO,
        outset: Outsets::ZERO,
    };

    /// A pass that only paints outward.
    pub const fn painting(outset: Outsets) -> Self {
        Self {
            inset: Outsets::ZERO,
            outset,
        }
    }

    /// A pass that only samples outward.
    pub const fn sampling(inset: Outsets) -> Self {
        Self {
            inset,
            outset: Outsets::ZERO,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            inset: self.inset.max(other.inset),
            outset: self.outset.max(other.outset),
        }
    }
}

/// The colour space a pass body is written in. The engine adapts at the boundary, so no
/// shader carries its own sRGB encode/decode pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Space {
    /// Linear light. The default, and the space intermediates are stored in.
    #[default]
    Linear,
    /// Gamma-encoded sRGB. The upstreams' fitted matrices and biases live here; a pass that
    /// declares it gets its inputs encoded and its output decoded by the engine.
    Gamma,
}

/// An approximation a pass makes, named so a frame trace can say it out loud.
///
/// These are not bugs and not switches: each one is a place where the honest answer was
/// unavailable or too expensive, and the cost of the shortcut is known. The point of naming
/// them is that a shortcut taken silently and a shortcut taken deliberately look identical in
/// the output — the first is how a fitted constant ends up in the wrong space for three
/// commits. A pass lists what it does; the trace prints the list next to the draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approximation {
    /// The body encodes to gamma around its own maths and decodes before returning, instead of
    /// declaring [`Space::Gamma`]. Legitimate when only *part* of the body is written in the
    /// encoded space — a colour mix fitted there, over samples that stay linear.
    EncodedBody,
    /// A blur read from a pyramid level whose sigma is not the one asked for.
    SubLevelTap,
    /// A node rendered at a resolution other than the display's, then reconstructed.
    ScaledNode,
    /// An elliptical sampling footprint collapsed to taps along one axis.
    AnisotropicEllipse,
}

impl Approximation {
    /// The word the trace prints, stable enough to grep.
    pub const fn name(self) -> &'static str {
        match self {
            Self::EncodedBody => "encoded-body",
            Self::SubLevelTap => "sub-level-tap",
            Self::ScaledNode => "scaled-node",
            Self::AnisotropicEllipse => "anisotropic-ellipse",
        }
    }
}

/// Which shader body a pass is, by name.
///
/// The name a paint gives its stage, and nothing more: the WGSL itself lives with the paint crate
/// that owns the shader (`riode-primitives::stage_source`), so this crate states *that* a pass has
/// a body without carrying a dialect it cannot compile. A pass with no body — a blend mode, a
/// test's stand-in — reports [`StageId::NONE`] and needs no other change, which is why this is a
/// defaulted method.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct StageId(&'static str);

impl StageId {
    /// A pass that contributes no shader at all.
    pub const NONE: Self = Self("");
    /// The named stage.
    pub const fn of(name: &'static str) -> Self {
        Self(name)
    }
    /// The name, for the backend that maps it to a source.
    pub const fn name(self) -> &'static str {
        self.0
    }
}

/// One step of a paint chain: names a shader body, streams its uniform lanes, and declares what
/// it reads and how far it reaches.
pub trait Pass: 'static {
    /// The flat colour this pass paints, when it paints one. A read-only hook
    /// for tools that inspect a chain (the devtools inspector's fill report);
    /// every pass that is not a flat colour reports `None`.
    fn solid_color(&self) -> Option<Color> {
        None
    }

    /// Which shader body this pass is, by name.
    ///
    /// The source is the paint crate's (`riode_primitives::stage_source`): core names the stage,
    /// the crate that owns the shader carries it, and the backend that compiles it asks for it by
    /// name. See `roadmap/architecture.md` — the paint ABI leaves core.
    fn stage(&self) -> StageId {
        StageId::NONE
    }

    /// A pass that carries its own body rather than naming a registered stage.
    ///
    /// This is the extension door, and it is deliberately a `&'static str` and not a dialect: a
    /// third-party primitive ships its own shader, the backend that compiles it asks here first,
    /// and core never learns what the text is. Every pass in this tree names a stage instead —
    /// `riode_primitives::stage_source` — so the shipped set has one table and no copies.
    fn own_body(&self) -> Option<&'static str> {
        None
    }
    /// The `f32` lanes this pass contributes to its group's uniform block.
    ///
    /// Lanes, not bytes: a parameter is a number, and how many bytes it becomes is the packer's
    /// business (`riode-primitives`), not this crate's. The count and the slice in [`Pass::params`]
    /// are the same fact, so a pass cannot declare one size and write another.
    fn param_lanes(&self) -> usize;

    /// Fills this pass's parameter lanes: `param_lanes()` of them, in declaration order.
    ///
    /// The slice is exactly as long as [`Pass::param_lanes`] reports and is pre-zeroed, so a pass
    /// that leaves a lane alone leaves it at zero. Writing by lane index cannot overrun a buffer —
    /// that is the whole reason this takes numbers and not bytes.
    fn params(&self, geo: &Geo, lanes: &mut [f32]);

    fn needs(&self) -> Needs {
        Needs::NONE
    }
    fn space(&self) -> Space {
        Space::Linear
    }
    /// The approximations this pass makes, for the trace and for the port's own audit.
    ///
    /// Empty by default: a pass that names nothing is claiming it renders exactly.
    fn approximations(&self) -> &'static [Approximation] {
        &[]
    }
    /// The blend this pass composes against what the previous passes in its group wrote.
    /// Non-normal also forces the group to have a destination to blend with.
    fn blend_mode(&self) -> BlendMode {
        BlendMode::Normal
    }
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::ZERO
    }
    /// Blur radius in logical px this pass asks of the capture pyramid. `0` when it reads
    /// only the sharp capture. Takes the geo for the same reason `reach` does: the radius is
    /// usually a fraction of the element.
    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        0.0
    }
    /// Shape-driven geometry resolution, applied before any uniform is written.
    fn resolve_geo(&self, _geo: &mut Geo) {}
}

/// A blend mode is a pass with no body: it contributes nothing to the colour and everything
/// to how the chain lands, which is what makes `composite=Blend::Multiply` expressible in
/// the same container as a shader.
impl Pass for BlendMode {
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn blend_mode(&self) -> BlendMode {
        *self
    }
}

/// Attaches a blend mode to any pass.
pub struct BlendedPass<P> {
    pub pass: P,
    pub mode: BlendMode,
}

impl<P: Pass> Pass for BlendedPass<P> {
    fn stage(&self) -> StageId {
        self.pass.stage()
    }
    fn param_lanes(&self) -> usize {
        self.pass.param_lanes()
    }
    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        self.pass.params(geo, lanes);
    }
    fn needs(&self) -> Needs {
        let mut needs = self.pass.needs();
        needs.isolate |= !self.mode.is_normal();
        needs
    }
    fn space(&self) -> Space {
        self.pass.space()
    }
    fn approximations(&self) -> &'static [Approximation] {
        self.pass.approximations()
    }
    fn blend_mode(&self) -> BlendMode {
        self.mode
    }
    fn reach(&self, geo: &Geo) -> Reach {
        self.pass.reach(geo)
    }
    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        self.pass.backdrop_sigma(geo)
    }
    fn resolve_geo(&self, geo: &mut Geo) {
        self.pass.resolve_geo(geo);
    }
}

/// `.blend(BlendMode::…)` on any pass.
pub trait PassExt: Pass + Sized {
    fn blend(self, mode: BlendMode) -> BlendedPass<Self> {
        BlendedPass { pass: self, mode }
    }
}

impl<P: Pass> PassExt for P {}
