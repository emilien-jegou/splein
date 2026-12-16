// Single responsibility: Retained per-node state, grouped by owning domain.
//
// `NodeState` used to be one flat bag of fields from five domains, so every pass touched
// every other pass's state through the same struct. The groups below draw the ownership
// lines the crate split follows: each group moves to its domain crate with the code that
// reads and writes it, while the tree keeps the arena and the hierarchy.

use crate::foundation::{Clip, Key, LayoutPresence, ResolvedRect, Transform};
use crate::input::handlers::NodeHandlers;
use crate::scene::SceneChunk;
use crate::tree::binding::NodeBindings;
use crate::tree::cache::LayoutCache;
use crate::tree::flags::DirtyFlags;
use crate::tree::id::NodeId;
use crate::tree::rect_epoch::RectEpoch;
use std::rc::Rc;

/// Invalidation flags, layout caches, bindings, and identity: owned by the tree itself.
#[derive(Default, Clone)]
pub struct CoreState {
    /// Active invalidation flags for this node.
    pub(crate) dirty: DirtyFlags,
    /// Cached layout calculations.
    pub(crate) cache: LayoutCache,
    /// Dynamic property bindings.
    pub(crate) bindings: NodeBindings,
    /// The transform this node was *declared* with, before pose components are folded in.
    ///
    /// `Node::transform` holds the composed value, so the declared part has to be kept
    /// separately: the reactive update path recomposes on every bound pose change and needs
    /// the declared transform to fold the pose into, not a value that already contains it.
    pub(crate) declared_transform: Transform,
    /// The camera this box was declared with, before a bound one writes over it.
    ///
    /// The same split as `declared_transform`: the reactive path recomposes from the declared value
    /// on every drain, so it needs what the declaration said rather than what it last wrote.
    pub(crate) declared_camera: Option<crate::foundation::Camera>,
    /// Layout footprint this node presents to its parent.
    pub(crate) presence: LayoutPresence,
    /// Keys of the children this node last reconciled.
    ///
    /// Informational baseline (presence/`<leaving>` bookkeeping reads it);
    /// reconciliation itself runs on every segments rebuild — equal keys can
    /// still carry changed static props, which only the rebuilt defs know.
    pub(crate) child_keys: Vec<Option<Key>>,
    /// Context values this node provides to its subtree: `(context id,
    /// erased signal reader)` pairs, nearest entry wins on lookup.
    ///
    /// Written by reconciliation from the node's declaration (so conditional
    /// providers appear and vanish with their nodes — no leaks, no stale
    /// entries), read by context resolution walks. `None` (the common case)
    /// costs one tag and is skipped outright.
    pub(crate) provided: Option<
        Vec<(
            crate::reactive::context::CtxId,
            crate::reactive::context::ProviderValue,
        )>,
    >,
    /// What the damage walk has established about this node's geometry, measured rather than
    /// guessed at (see [`RectEpoch`]).
    ///
    /// This replaces the static-subtree proof: that proof was an *inference* — "no bindings, so
    /// nothing below can move" — and an inference is only as good as its enumeration of the doors.
    /// The epoch is the door's own report, which is why it can prune a row that reads a signal.
    pub(crate) rect_epoch: RectEpoch,
    /// The exit run in flight, when presence is keeping this removed node
    /// mounted. Set by reconciliation's Remove arm, advanced by the engine's
    /// presence step, cleared when the node is purged.
    pub(crate) leaving: Option<crate::dsl::presence_exit::ExitRun>,
    /// The enter run in flight, when the node declared `enter=` and mounted
    /// fresh. Started at mount (with the stagger delay), advanced by the
    /// engine's presence step, dropped when the axes land.
    pub(crate) entering: Option<crate::dsl::presence_exit::ExitRun>,
    /// The removal contract this node was mounted under: `Wait` keeps the
    /// leaver in flow until the exit lands, `Pop` takes it out of the child
    /// order the moment removal is decided. Set at mount from the element's
    /// presence-mode transport, read by reconciliation's Remove arm.
    pub(crate) exit_mode: crate::dsl::presence::PresenceMode,
    /// The leaving signal the presence container published for its subtree:
    /// the engine's Remove arm sets it `true` the moment the exit run
    /// starts. `None` — the common case — for nodes mounted without a
    /// presence wrapper.
    pub(crate) leave_signal: Option<crate::reactive::Signal<bool>>,
    /// The child list a blocking departure is holding back.
    ///
    /// `use_exit_block` says the replacement must not mount until the leaver is gone, so the new list
    /// is parked here instead of being reconciled: the parent keeps the children it has, and the
    /// purge of the last blocking leaver is what takes this out and reconciles it. `None` for every
    /// parent that is not waiting, which is all of them almost always.
    pub(crate) held_children: Option<Vec<crate::dsl::Element>>,
    /// The padding this node was laid out with, its shares already resolved.
    ///
    /// A padding states its sides as [`crate::foundation::Inset`]s — a distance or a share of the
    /// containing block — and only layout knows the containing block. Paint needs the used number
    /// again (a text run is shaped inside the content box), so layout records it here rather than
    /// letting paint guess a containing block it cannot see. Written before the first paint of any
    /// node, and kept across a cached frame, which is right: a cached frame used the same padding.
    pub(crate) used_padding: crate::foundation::Padding,
    /// The content box width this node resolved for itself in the current layout pass.
    ///
    /// It is the *containing block* of this node's children: a share in a child's padding or margin
    /// is a fraction of this number, and the parent is always the one that knows it. Reset to zero
    /// for a node that has never been laid out, which reads as "no block yet" rather than as a width.
    pub(crate) content_width: f32,
}

/// Opaque per-node state owned by a leaf implementation (cached layouts,
/// selection, settle placement — whatever the leaf keeps across frames).
///
/// The engine never looks inside: the leaf stores an `Rc` of its own state
/// type here on first touch and downcasts it back on every access. The slot
/// survives same-type re-reconciles (the state must outlive leaf *instances*,
/// which are replaced whenever their declaration changes), and a leaf whose
/// type does not match simply replaces the slot.
pub type LeafStateSlot = Option<Rc<dyn std::any::Any>>;

/// Pointer interaction state: owned by the input domain.
#[derive(Default, Clone)]
pub struct InputState {
    /// Pointer interaction handlers declared by this node.
    ///
    /// Kept beside the bindings because both are per-node closures that survive
    /// reconciliation behind one pointer clone.
    pub(crate) handlers: NodeHandlers,
    /// The axes handle this node's element declared, with the resolved bits
    /// the router writes. `None` for nodes whose element declares no axes.
    pub(crate) axes: Option<crate::dsl::axis::AxisBits>,
    /// Typed event listeners this node carries, shared with the handle that declared them.
    ///
    /// Filled from an `ElementRef` at bind time and left alone by reconciliation: the `Rc` inside is
    /// the ref's, so re-installing it per rebuild re-installs the *same* listeners rather than a copy.
    pub(crate) typed: crate::event::TypedListeners,
}

impl NodeState {
    /// The axes this node declares, as a tool reads them: name, kind, where the value comes from,
    /// and the value itself when it is a flag.
    ///
    /// Empty for a node whose element declares none. This is the seam a devtools panel paints from —
    /// an axis that "does nothing" is `AxisSource::Unbound` here, which is the answer an author
    /// cannot get from the view.
    pub fn axes_report(&self) -> Vec<crate::dsl::axis::AxisReport> {
        self.input
            .axes
            .as_ref()
            .map(|bits| bits.handle.report())
            .unwrap_or_default()
    }

    /// The padding this node was laid out with, its shares already resolved.
    ///
    /// The seam paint reads: a leaf shapes its content inside the content box, and a share in the
    /// padding was resolved against a containing block only layout could name.
    pub fn used_padding(&self) -> crate::foundation::Padding {
        self.core.used_padding
    }
}

/// Retained paint output: owned by the scene domain.
#[derive(Default, Clone)]
pub struct SceneState {
    /// Retained Display List chunk for this node's stacking context (O(1) compile bypass).
    pub(crate) retained_chunk: Option<SceneChunk>,
    /// The chunk root whose stream carries this node's own commands, as the last partition found it.
    ///
    /// A mark has to lift [`DirtyFlags::CONTENT_DIRTY`] to exactly that node and no further, and
    /// answering "which chunk will emit me" from the tree at mark time means re-deriving the whole
    /// boundary rule — with its sibling and band conditions — on the hottest path in the engine.
    /// Stamped instead by `Partition::collect`, which decides it top-down already. Stale answers are
    /// the one thing this cannot be allowed to give, so it is only read beside
    /// `TreeArena::chunk_owner_epoch`: an unstamped tree, or a shape that moved since, answers "no
    /// owner" and the mark falls back to the conservative lift that cannot be wrong.
    pub(crate) chunk_owner: Option<NodeId>,
    /// For this node's children, which of them open a chunk of their own — the partition's answer,
    /// in the order the children were in when it ran.
    ///
    /// The boundary rule has three inputs the tree cannot hand out independently: the style facts, the
    /// child list, and whether an in-pass band hangs over the subtree. Three walks need the answer
    /// (the partition, the stacking-context builder and the inline emit loop), and each threads its
    /// own `band` down its own recursion — so the same rule answered three ways, which is exactly the
    /// drift `chunk_rule`'s header refuses. When they disagreed the consequence was not a slow frame:
    /// a child the partition kept inline and the emit loop skipped was compiled by *nobody*, so its
    /// dirt never cleared and the damage walk failed the frame on the pruned ancestor above it
    /// (`examples/draw`, closing the picker card).
    ///
    /// The partition writes it; the other two read it. An absent or wrong-length list means the
    /// children moved since the partition ran, and the caller falls back to the rule as before.
    pub(crate) child_chunks: smallvec::SmallVec<[bool; 8]>,
}

/// Committed paint bounds: owned by the pipeline domain.
#[derive(Default, Clone)]
pub struct PaintState {
    /// Absolute screen-space bounding box committed during the last paint pass.
    ///
    /// Covers the union of where the box was drawn and where its content was laid out,
    /// so vacated pixels are always recoverable.
    pub(crate) last_painted_bounds: Option<ResolvedRect>,
    /// Absolute bounds of the content itself on the last paint pass.
    ///
    /// Tracked separately because content can change inside a stationary box: an
    /// accordion item that is fully open re-lays its content out while its render box
    /// happens to sit still, and those pixels still need repainting.
    pub(crate) last_painted_flow: Option<ResolvedRect>,
    /// Bounding box enclosing this node and all of its visual descendants.
    pub(crate) subtree_bounds: ResolvedRect,
    /// The clip this node was painted under, with its own ancestors' clips folded in.
    ///
    /// The one part of "where this node's pixels are" that its box does not state: clipping bounds
    /// what is drawn without moving it, so a subtree under a clip that *changed* has every pixel the
    /// same and every visible extent different. The damage walk prunes on it for the same reason it
    /// prunes on the box. Meaningful only where `last_painted_bounds` is `Some`.
    pub(crate) last_painted_clip: Option<Clip>,
}

/// Internal engine runtime state attached to a retained arena node.
#[derive(Default, Clone)]
pub struct NodeState {
    pub(crate) core: CoreState,
    pub(crate) input: InputState,
    /// Opaque state owned by the leaf implementation (see [`LeafStateSlot`]).
    ///
    /// Public on purpose, and the one field of this struct that is: a leaf outside this crate
    /// (`riode-primitives`' text run, an app's own primitive) stores its layout cache here, so the
    /// slot is the *extension point*. Everything around it — the flags, the bindings, the presence
    /// signals, the paint bounds — is the tree's, and crate-only (`roadmap/audit.md` H3).
    pub leaf_state: LeafStateSlot,
    pub(crate) scene: SceneState,
    pub(crate) paint: PaintState,
}
