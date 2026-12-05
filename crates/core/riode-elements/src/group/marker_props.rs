// Responsibility: The paint-marker passthrough bundle a component spreads onto its box —
// named GroupViewProp values applied in marker order; a duplicate is a debug panic and a
// release last-wins.

use riode_core::reactive::prop::IntoPropValue;
use riode_core::dsl::GroupViewProp;
use std::rc::Rc;

use super::GroupElement;

/// A typed bundle of named paint props (T5.7): the component-side channel of
/// the same marker contract `view!` applies on `<g fill=...>`.
///
/// A component that wants callers to paint its box takes the reserved
/// `paint: GroupMarkerProps` argument — the name is the contract, the
/// builder grows one setter per standard marker — and spreads it onto its
/// own `<g {..paint}>`. Each setter evaluates the arguments once and stores one
/// op, so a signal stays live; application order is the marker contract's —
/// the element sorts by `(ORDER, NAME)`. A marker named twice in one bundle
/// collides loudly instead of silently overwriting.
///
/// Deliberately separate from [`GroupPositionProps`](super::GroupPositionProps):
/// position is layout, paint is stage order, and the two do not mix.
/// One recorded marker: its name (for the duplicate check) and the op that
/// applies it to a group builder. Slot-addressed by name, so a duplicate replaces
/// in place.
type MarkerOp = ( &'static str, Rc<dyn Fn(GroupElement) -> GroupElement>);

#[derive(Clone, Default)]
pub struct GroupMarkerProps {
    ops: Vec<MarkerOp>,
}

impl GroupMarkerProps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one marker prop: the arguments are evaluated now (a signal stays
    /// a live binding), the application runs at the spread site.
    ///
    /// Naming a marker twice **panics in debug builds** and, in release, keeps
    /// the later value in the earlier slot with a log — the same no-crash
    /// contract as the foundation literals. Keeping the slot means the
    /// application order stays the one the caller wrote.
    pub fn prop<M: GroupViewProp>(self, args: impl IntoPropValue<M::Args>) -> Self
    where
        M::Args: Clone,
    {
        if self.ops.iter().any(|(name, _)| *name == M::NAME) {
            let msg = format!(
                "duplicate paint prop `{}`: a marker may ride one bundle only once",
                M::NAME
            );
            #[cfg(debug_assertions)]
            panic!("{msg}");
            #[cfg(not(debug_assertions))]
            tracing::warn!("{msg}; the later value wins");
        }
        let value = args.into_prop_value();
        let mut out = self;
        let op: MarkerOp = (
            M::NAME,
            Rc::new(move |builder: GroupElement| builder.prop_with::<M>(value.clone())),
        );
        match out.ops.iter_mut().find(|(name, _)| *name == M::NAME) {
            Some(slot) => *slot = op,
            None => out.ops.push(op),
        }
        out
    }

    /// Applies every stored marker to a group builder, in write order — the
    /// element composes them by `(ORDER, NAME)`. This is what a `{..paint}`
    /// spread expands to.
    pub fn apply_to(&self, builder: GroupElement) -> GroupElement {
        self.ops
            .iter()
            .fold(builder, |builder, (_, op)| op(builder))
    }

    /// Whether any marker has been recorded.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// The recorded marker names, in write order.
    pub fn names(&self) -> Vec<&'static str> {
        self.ops.iter().map(|(name, _)| *name).collect()
    }
}
