// Responsibility: The `ref=` attribute's accepted handle types — element and portal anchors share one binding path.

use super::element_ref::ElementRef;
use super::portal_ref::PortalRef;

/// What `ref={...}` may bind: a geometry handle or a portal anchor.
///
/// Both handles attach during reconciliation, when the node id is known, so
/// one binding path serves both and the attribute stays `ref=` either way.
#[derive(Clone)]
pub enum RefTarget {
    /// A read-only geometry handle ([`ElementRef`]).
    Element(ElementRef),
    /// A portal anchor ([`PortalRef`]): content mounted elsewhere lands here.
    Portal(PortalRef),
}

impl From<ElementRef> for RefTarget {
    fn from(handle: ElementRef) -> Self {
        Self::Element(handle)
    }
}

impl From<PortalRef> for RefTarget {
    fn from(handle: PortalRef) -> Self {
        Self::Portal(handle)
    }
}