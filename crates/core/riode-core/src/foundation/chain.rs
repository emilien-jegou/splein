// Responsibility: The `Chain` container: an ordered, immutably shared list of passes.

#![allow(clippy::arc_with_non_send_sync)] // Immutable chains are shared but evaluated on the UI thread.

use super::blend::BlendMode;
use super::geo::Geo;
use super::invalidation::Invalidation;
use super::pass::{Approximation, Needs, Pass, Reach, Space};
use std::fmt;
use std::sync::Arc;

/// An ordered chain of passes. The list is immutable once authored: equality and hashing are
/// identity of the shared list, so a chain clones for free and crosses pipeline boundaries
/// as one value.
#[derive(Clone)]
pub struct Chain {
    pub passes: Arc<Vec<Arc<dyn Pass>>>,
}

impl Chain {
    pub fn empty() -> Self {
        Self {
            passes: Arc::new(Vec::new()),
        }
    }

    pub fn collect<I, P>(passes: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Pass,
    {
        Self {
            passes: Arc::new(
                passes
                    .into_iter()
                    .map(|p| Arc::new(p) as Arc<dyn Pass>)
                    .collect(),
            ),
        }
    }

    /// Builds a chain from already-boxed passes (the `surface=[…]` list form).
    pub fn from_boxes(passes: Vec<Box<dyn Pass>>) -> Self {
        Self {
            passes: Arc::new(passes.into_iter().map(Arc::from).collect()),
        }
    }

    /// Returns a new chain with one additional pass, sharing all existing passes. This lets
    /// independently-authored named props compose without requiring passes to implement
    /// `Clone`.
    pub fn with_pass<P: Pass>(&self, pass: P) -> Self {
        let mut passes = self.passes.as_ref().clone();
        passes.push(Arc::new(pass));
        Self {
            passes: Arc::new(passes),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }

    /// Whether every pass in the chain is a no-op, so the chain can be dropped whole.
    ///
    /// An empty chain answers true: it is the identity too, and every caller that cares about the
    /// difference asks [`Chain::is_empty`] first. The question this answers is the composite one —
    /// a layer that exists only to run a chain of identity passes draws what painting directly
    /// would have drawn, and pays an offscreen target for the privilege.
    pub fn is_identity(&self) -> bool {
        self.passes.iter().all(|pass| pass.identity())
    }

    pub fn passes(&self) -> &[Arc<dyn Pass>] {
        &self.passes
    }

    /// Folds every pass's reach, per edge.
    pub fn reach(&self, geo: &Geo) -> Reach {
        self.passes
            .iter()
            .fold(Reach::ZERO, |reach, pass| reach.union(pass.reach(geo)))
    }

    /// Widest blur any pass asks of the capture pyramid, in logical px.
    ///
    /// Only `backdrop_sigma` counts. How far a pass *samples* is [`Self::reach`]'s `inset`,
    /// and that bounds the capture region — folding it in here would turn a lens' 40 px of
    /// sampling into a 40 px blur and erase the detail the lens is supposed to bend.
    pub fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        self.passes
            .iter()
            .filter_map(|pass| {
                pass.needs()
                    .backdrop
                    .map(|_| pass.backdrop_sigma(geo))
            })
            .fold(0.0, f32::max)
    }

    /// Whether any pass reads the layer's own content texture, or closes itself into a group that
    /// has to be materialised before it runs.
    ///
    /// The sibling of [`Self::reads_backdrop`], and the more dangerous one: a content read lands
    /// *inside* the element's own box, so the pixel it can get wrong is a pixel inside the damage
    /// rather than a band around it. It is stated here through `Needs::content` rather than through
    /// [`Pass::reach`], because a reach is a distance an author can forget to declare and this is
    /// the fact the reader is built on — `tests/layer_body_complete.rs` is the probe for a pass
    /// that read at a distance and declared nothing.
    pub fn reads_content(&self) -> bool {
        self.passes.iter().any(|pass| {
            let needs = pass.needs();
            needs.content || needs.isolate
        })
    }

    /// Whether any pass reads the parent capture.
    pub fn reads_backdrop(&self) -> bool {
        self.passes.iter().any(|pass| {
            let needs = pass.needs();
            needs.backdrop.is_some() || !pass.blend_mode().is_normal()
        })
    }

    /// How the chain lands on the target it writes: the blend of its final pass.
    ///
    /// This is the fixed-function state of the last group's draw when the chain writes into
    /// its parent, and the reason a chain of one empty `BlendMode` pass is meaningful.
    pub fn landing(&self) -> BlendMode {
        self.passes
            .last()
            .map_or(BlendMode::Normal, |pass| pass.blend_mode())
    }

    /// Whether any pass forces its group to be closed into a texture.
    ///
    /// `Needs::backdrop` belongs here too: a capture is a texture, and the only thing that
    /// creates one is an isolated layer. A pass that samples the parent capture in a phase
    /// other than `composite` is therefore asking for the layer it has not been given yet —
    /// without this, a per-node backdrop read renders against a dummy capture.
    pub fn requires_isolation(&self) -> bool {
        self.passes.iter().any(|pass| {
            let needs = pass.needs();
            needs.isolate || needs.content || needs.backdrop.is_some() || !pass.blend_mode().is_normal()
        })
    }

    /// Identity equality: the chain is immutable once authored.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.passes, &other.passes)
    }

    /// The classes of input that can invalidate anything this chain produced.
    ///
    /// Derived from the passes' own declarations — never authored beside them — so a pass that
    /// starts sampling the parent capture is accounted for by the cache without anyone
    /// remembering to say so. The chain's own content and scale are always included: the texture
    /// it was drawn from and the density it was rasterised at are inputs no pass has to ask for.
    pub fn invalidation(&self) -> Invalidation {
        super::invalidation::of_passes(&self.passes).union(Invalidation::OWN)
    }
}

impl PartialEq for Chain {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.passes, &other.passes)
    }
}

impl fmt::Debug for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chain")
            .field("passes", &self.passes.len())
            .finish()
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::empty()
    }
}

impl<P: Pass> From<P> for Chain {
    fn from(pass: P) -> Self {
        Self::collect([pass])
    }
}

// One pass in, one chain out: `From<P>` is the only conversion, because `Chain::collect` already
// takes any `IntoIterator<Item = P>` and a `Vec<P>`/`[P; N]` impl would only shadow it. The boxed
// path below stays: it is the heterogeneous bridge the `[…]` list form needs.

impl From<Vec<Box<dyn Pass>>> for Chain {
    fn from(passes: Vec<Box<dyn Pass>>) -> Self {
        Self::from_boxes(passes)
    }
}

impl From<Box<dyn Pass>> for Chain {
    fn from(pass: Box<dyn Pass>) -> Self {
        Self::from_boxes(vec![pass])
    }
}

/// `surface={|geo: &Geo| …}`: the macro wraps the closure so it re-evaluates per frame against
/// the fresh `Geo`.
pub struct GeoFn<F>(pub F);

impl<F, P> Pass for GeoFn<F>
where
    F: Fn(&Geo) -> P + 'static,
    P: Pass,
{
    fn body(&self) -> &'static str {
        (self.0)(&Geo::default()).body()
    }
    fn param_lanes(&self) -> usize {
        (self.0)(&Geo::default()).param_lanes()
    }
    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        (self.0)(geo).params(geo, lanes);
    }
    fn needs(&self) -> Needs {
        (self.0)(&Geo::default()).needs()
    }
    fn space(&self) -> Space {
        (self.0)(&Geo::default()).space()
    }
    fn approximations(&self) -> &'static [Approximation] {
        (self.0)(&Geo::default()).approximations()
    }
    fn blend_mode(&self) -> BlendMode {
        (self.0)(&Geo::default()).blend_mode()
    }
    fn reach(&self, geo: &Geo) -> Reach {
        (self.0)(geo).reach(geo)
    }
    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        (self.0)(geo).backdrop_sigma(geo)
    }
    fn resolve_geo(&self, geo: &mut Geo) {
        (self.0)(geo).resolve_geo(geo);
    }
}
