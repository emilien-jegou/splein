// Responsibility: The `Pass` contract and the `Chain` container shared by every paint phase.

#![allow(clippy::arc_with_non_send_sync)] // Immutable chains are shared but evaluated on the UI thread.

use super::blend::BlendMode;
use super::geo::Geo;
use super::outsets::Outsets;
use std::hash::{Hash, Hasher};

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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

/// The concrete paint behind a pass, when the caller knows what it is looking for.
///
/// The paint ABI names no value type — not a flat colour, not a stop, not a shader name — so a pass
/// cannot answer "what colour am I?" any more than core can ask. A tool that must know (the
/// inspector's fill report) names the paint instead: `concrete::<Solid>(pass)`. The downcast is a
/// supertrait upcast, so no `impl Pass` gains a line and no pass can lie about what it is.
pub fn concrete<T: 'static>(pass: &dyn Pass) -> Option<&T> {
    (pass as &dyn std::any::Any).downcast_ref::<T>()
}

/// One step of a paint chain: names a shader body, streams its uniform lanes, and declares what
/// it reads and how far it reaches.
///
/// `Any` is a supertrait so a tool can name the paint it is looking at — see [`concrete`]. It is the
/// only reason, and it is why the ABI needs no value type of its own: a pass says what it *is*, and
/// `downcast_ref` answers "a `Solid`, with this colour". `Solid` is therefore free to hold whatever
/// it likes, and a peer toolkit implementing this trait fits nothing of core's vocabulary.
pub trait Pass: 'static + std::any::Any {
    /// This pass's program body, in full, as opaque text.
    ///
    /// **Opaque on purpose, and the word `opaque` is load-bearing.** This crate is below the one
    /// that composes modules — `riode-render-contract` depends on it, not the other way round — so
    /// the paint ABI has to carry a body without being able to say what language the body is in.
    /// The language belongs to the crate that compiles it, and that is the whole of the Zero-GPU
    /// contract here: core hands over text, the engine decides what a text means. A name or type
    /// in this crate that spells a shading language is therefore a violation rather than a
    /// convenience, and `cargo lint`'s `backend-vocabulary` rule now covers every file of this
    /// crate (`roadmap/render-contract.md` A12).
    ///
    /// One door, and the pass answers it: the body sits in the module that declares the paint and
    /// its parameter lanes, so a pass cannot name a body that is not there. The composer asks this
    /// and nothing else — there is no registry to fall back to, and therefore no name that resolves
    /// to an empty body by accident.
    ///
    /// `""` is a pass that contributes no colour at all, which in this tree is exactly the set of
    /// blend modes.
    fn body(&self) -> &'static str {
        ""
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

    /// A counter that must change whenever this pass could answer differently for the same geo.
    ///
    /// The chunk cache keys paint by *structural* identity — body, lane count, needs, blend, space —
    /// so that a chain rebuilt from the same programs reuses a retained chunk instead of missing. The
    /// price of that is this door: a pass whose `params` reads state behind a `Cell`, a signal or any
    /// other mutable handle is invisible to a structural key, and a retained chunk would replay its
    /// old uniforms over a changed value. A pass with real state owns a revision and folds that state
    /// into it; the default is the honest answer for a pass whose uniforms are a pure function of the
    /// geo its author reads.
    ///
    /// Two duties come with the number. Returning a new value re-keys the cache, so the chunk
    /// re-encodes; it does not schedule damage. A pass whose output changes without the tree
    /// changing must mark the damage itself, or the frame that would have re-played the stale
    /// uniforms never paints at all.
    fn revision(&self) -> u64 {
        0
    }

    /// Whether this pass leaves the fragment it is applied to unchanged, so it contributes nothing.
    ///
    /// A pass answers true only when it can *prove* it is a no-op — `Opacity(1.0)` multiplies alpha
    /// by one, a normal blend over the previous passes lands exactly what they wrote. The compile
    /// step reads this to drop an entire composite chain, and with it the offscreen layer the chain
    /// would have forced: `opacity=1.0` costs a layer pair and an effect draw per node today for a
    /// multiply by one, because `LayerPaint::requires_isolation` only asks whether a composite chain
    /// exists, never what it says.
    ///
    /// The default is `false`. The two mistakes are not symmetric: a pass that stays silent about
    /// being the identity costs a pass, and a pass that claims it wrongly loses a picture.
    fn identity(&self) -> bool {
        false
    }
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
    fn body(&self) -> &'static str {
        self.pass.body()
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
    fn identity(&self) -> bool {
        // Normal over what the previous passes wrote is what writing them alone would have landed;
        // any other mode asks the destination for something it does not have yet.
        self.mode.is_normal() && self.pass.identity()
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

/// Hashes every declared fact that decides which shader a pass compiles into.
///
/// This is the one definition of "the same program" in the tree, and it is here because there used
/// to be two: the chunk key (`scene::command::hash_chain`) and the engine's material cache
/// (`composition_signature`) each enumerated the declared facts by hand, and an enumeration in two
/// places drifts — the fact one of them forgot is a cache hit for a program that changed, which is
/// wrong pixels rather than a slow frame. `space` is the fact that had already drifted: the
/// composer emits gamma wrapping from it (`gamma = space == Space::Gamma` in
/// `compose_group`), and neither key hashed it, so two paints differing only in a pass's declared
/// space shared one compiled module.
///
/// What belongs here is *code*, not values: the body, the lane count that sizes its uniform block,
/// what it reads, how it blends, and the space it is written in. What does not: `revision` (an
/// instance's state, not its program — the chunk key adds it), `reach` and `backdrop_sigma` (values
/// that size a capture, not a module), and `approximations` (a declaration the trace prints).
pub fn hash_descriptor<H: Hasher>(pass: &dyn Pass, h: &mut H) {
    pass.body().hash(h);
    pass.param_lanes().hash(h);
    pass.needs().bits().hash(h);
    (pass.blend_mode() as u8).hash(h);
    (pass.space() as u8).hash(h);
}

/// `.blend(BlendMode::…)` on any pass.
pub trait PassExt: Pass + Sized {
    fn blend(self, mode: BlendMode) -> BlendedPass<Self> {
        BlendedPass { pass: self, mode }
    }
}

impl<P: Pass> PassExt for P {}

#[cfg(test)]
#[path = "pass_tests.rs"]
mod pass_tests;
