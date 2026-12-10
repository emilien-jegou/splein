// Responsibility: The client-side tab-stop record: how a control joins the tab order and which control owns focus.
//
// None of this reaches the engine. A tab stop is a client fact — a `ControlKey`, a policy, and an
// `ElementRef` for geometry — and focus is a signal, so the same code runs in a headless test
// as in a window.

use crate::control::ControlKey;
use crate::keymap::ScopeId;
use riode_core::dsl::ElementRef;
use riode_elements::scroll::ScrollHandle;
use std::rc::Rc;

/// How a control joins the tab order.
///
/// Mirrors the DOM's `tabindex` tiers, including the trap: positive values are hoisted ahead of
/// the document order, so they make order depend on numbers written in unrelated places. The
/// registry warns when more than a couple appear.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum TabIndex {
    /// In document (mount) order — `tabindex="0"`.
    #[default]
    Auto,
    /// Hoisted ahead of [`TabIndex::Auto`], ascending, then by mount order — `tabindex="n"`.
    Value(i32),
    /// Focusable by press or by `focus()`, skipped by Tab — `tabindex="-1"`.
    Programmatic,
}

/// Which modality last moved focus — the `:focus-visible` axis.
///
/// A control focused by a press is focused but not ringed; the ring is what "the user is driving
/// this from the keyboard" looks like.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum FocusMode {
    /// A pointer interaction last decided where focus is.
    #[default]
    Pointer,
    /// A key interaction last decided where focus is.
    Keyboard,
}

/// One registered tab stop.
///
/// Everything the tab walk needs, and nothing the engine owns: geometry arrives through the
/// `ElementRef` the wrapper bound, so "is it laid out / is it on screen" is a pull, not a
/// subscription.
#[derive(Clone)]
pub(crate) struct Entry {
    /// The control's minted identity. Not its name: a name is a label, and two controls may share
    /// one ([`ControlKey`]).
    pub(crate) key: ControlKey,
    pub(crate) index: TabIndex,
    pub(crate) node: ElementRef,
    /// Reactive skip: a control that reports `false` stays registered but out of the walk, so a
    /// disabled-then-enabled control does not lose its place in the order.
    pub(crate) enabled: Option<Rc<dyn Fn() -> bool>>,
    /// What Enter and Space do while this control owns focus.
    pub(crate) on_activate: Option<Rc<dyn Fn()>>,
    /// Explicit ordering within the `Auto` tier, for containers whose mount order is not their
    /// visual order. `None` keeps mount order.
    pub(crate) order: Option<i32>,
    /// The focus scope this stop belongs to, if any.
    ///
    /// Declared by the call site rather than inherited from an ambient "current scope": riode builds
    /// children before their parent, so there is no ambient scope to inherit at registration time.
    /// A trap is then a filter over entries, which is a pure query over data.
    pub(crate) scope: Option<ScopeId>,
    /// Scrollers wrapping this stop, nearest first. Registered rather than discovered: the client
    /// already holds the handles it passed to the scroll views, and a geometric search cannot tell
    /// an enclosing viewport from an adjacent one.
    pub(crate) scrollers: Vec<ScrollHandle>,
}

impl Entry {
    /// Whether this stop is laid out and enabled right now.
    ///
    /// A stop with no published rect has never been laid out or has been unmounted; either way
    /// tabbing to it would move focus somewhere the user cannot see. The `Programmatic` tier is
    /// the tab walk's business, not this predicate's — see `Registry::walk_order`.
    pub(crate) fn is_reachable(&self) -> bool {
        if let Some(enabled) = self.enabled.as_ref() {
            if !enabled() {
                return false;
            }
        }
        self.node.rect().is_some()
    }
}
