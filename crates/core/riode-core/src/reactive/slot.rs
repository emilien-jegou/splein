// Responsibility: One ordinal hook slot — the value an instance filed, and what filed it.
//
// The metadata exists for one diagnostic: a rebuild that recalls slot 3 and finds a different kind
// of hook there. Without it, the recall is a type miss, the hook allocates fresh state, and the
// component silently starts over — or worse, two hooks of the same type exchange their state and
// nothing anywhere says so. With it, the report can name the component instance, the ordinal, both
// type names and both call sites.

use std::any::Any;
use std::panic::Location;
use std::rc::Rc;

use super::scope_identity::ScopeIdentity;

/// What a component instance filed at one hook slot.
#[derive(Clone)]
pub(crate) struct SlotEntry {
    value: Rc<dyn Any>,
    type_name: &'static str,
    site: Option<&'static Location<'static>>,
}

impl SlotEntry {
    pub(crate) fn new(
        value: Rc<dyn Any>,
        type_name: &'static str,
        site: Option<&'static Location<'static>>,
    ) -> Self {
        Self {
            value,
            type_name,
            site,
        }
    }

    /// The filed value, handed over: teardown drops these outside the runtime borrow.
    pub(crate) fn into_value(self) -> Rc<dyn Any> {
        self.value
    }

    /// The filed value, downcast to `T`, or `None` when this slot holds another type.
    pub(crate) fn get<T: Clone + 'static>(&self) -> Option<T> {
        self.value.downcast_ref::<T>().map(|value| (*value).clone())
    }

    /// The diagnostic a mismatched recall deserves: what was here, what asked, and where each
    /// allocated from.
    ///
    /// Composed here and reported by the caller as an incident: the component keeps rendering with
    /// that one slot reset, so this text is what a developer reads in the console rather than the
    /// head of a panic block.
    pub(crate) fn mismatch_report(
        &self,
        owner: &ScopeIdentity,
        slot: usize,
        wanted: &'static str,
        current: Option<&'static Location<'static>>,
    ) -> String {
        format!(
            "hook #{slot} of component `{owner}` changed kind: it held {} \
             (allocated at {}), and this build asked for {wanted} (at {}). \
             A hook that can move, sit behind a conditional or follow an early return must be \
             keyed (`use_signal!(\"name\", …)`) or live in a keyed scope",
            self.type_name,
            site_text(self.site),
            site_text(current),
        )
    }

    /// Whether this entry was allocated from a different call site than `current`.
    ///
    /// Same type, different place: the slot holds *a* value of the right shape, which is exactly
    /// the case where two hooks can exchange state without a type mismatch to catch it.
    pub(crate) fn shifted_from(&self, current: Option<&'static Location<'static>>) -> bool {
        match (self.site, current) {
            (Some(filed), Some(now)) => filed != now,
            _ => false,
        }
    }

    /// Both sites, for a shift report: where it was filed, and where it is asked for now.
    pub(crate) fn sites(&self, current: Option<&'static Location<'static>>) -> (String, String) {
        (site_text(self.site), site_text(current))
    }
}

fn site_text(site: Option<&'static Location<'static>>) -> String {
    match site {
        Some(site) => format!("{}:{}", site.file(), site.line()),
        None => "an unknown site".to_string(),
    }
}
