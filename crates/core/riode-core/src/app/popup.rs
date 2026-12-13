// Responsibility: What a popup asks of a host — where it is placed, against what, and whether it holds the seat.

use super::window::{RootFactory, WindowHandle, WindowId, Windows};

/// What a popup is placed against, in the parent's logical coordinates.
///
/// A menu names its trigger's box, a tooltip usually the same box from the other side, and a context
/// menu names the pointer. All three are one shape: an anchor rect the host hands to its positioner.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum PopupAnchor {
    /// A box in the parent, in logical points from the parent's content origin.
    Rect {
        /// Left edge.
        x: f32,
        /// Top edge.
        y: f32,
        /// Width.
        w: f32,
        /// Height.
        h: f32,
    },
    /// A single point: the pointer, for a context menu.
    Point {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// Nowhere in particular — centred in the parent's region.
    Centered,
}

impl PopupAnchor {
    /// The anchor as the host's positioner wants it: a rect, and a point is a rect with no area.
    ///
    /// One accessor rather than a match at every call site, because "a point is a degenerate rect" is
    /// the whole of the difference between a context menu and a tooltip at the seam.
    #[must_use]
    pub fn rect(self) -> Option<(f32, f32, f32, f32)> {
        match self {
            Self::Rect { x, y, w, h } => Some((x, y, w, h)),
            Self::Point { x, y } => Some((x, y, 0.0, 0.0)),
            Self::Centered => None,
        }
    }
}

/// Which edge of the anchor the popup sits against.
///
/// States the intent and not the outcome: a host whose positioner knows the available region flips
/// and slides the popup itself, which is why no fallback list is carried here.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PopupSide {
    /// Under the anchor — a dropdown, a context menu.
    #[default]
    Below,
    /// Over the anchor — a tooltip above its trigger.
    Above,
    /// To the right of the anchor.
    Right,
    /// To the left of the anchor.
    Left,
}

impl From<&str> for PopupSide {
    /// Reads the spelling a `view!` writes — `side="above"`.
    ///
    /// The grammar's own convention: a debug build names the typo, a release build logs and falls back
    /// on the default, because a menu on the wrong side of its trigger is a worse outcome than a
    /// warning nobody read.
    fn from(spelling: &str) -> Self {
        match spelling {
            "below" => Self::Below,
            "above" => Self::Above,
            "right" => Self::Right,
            "left" => Self::Left,
            other => {
                debug_assert!(false, "`side` is below, above, right or left, not {other:?}");
                tracing::warn!("riode: unknown `side={other:?}`; placing the popup below its anchor");
                Self::default()
            }
        }
    }
}

/// One popup, as core asks a host for it.
///
/// Everything a host cannot decide is here and everything it alone can decide is not: the size the
/// content wants is stated, the placement it settles on is not.
#[derive(Clone, Debug)]
pub struct PopupRequest {
    /// The window it belongs to. A popup whose parent closes is gone with it.
    pub parent: WindowId,
    /// What it is placed against.
    pub anchor: PopupAnchor,
    /// Which edge of the anchor it sits against.
    pub side: PopupSide,
    /// A gap between the anchor and the popup, in logical points.
    pub offset: (f32, f32),
    /// The size the content asks for. A host may shrink it to the region it must stay inside.
    pub size: (u32, u32),
    /// Whether the seat is grabbed: `true` for a menu, which dismisses on a click outside, `false` for
    /// a tooltip, which does not steal the pointer it is describing.
    pub grab: bool,
}

impl PopupRequest {
    /// A popup against one anchor box, which is what a dropdown, a menu and a tooltip all are.
    #[must_use]
    pub fn against(parent: WindowId, anchor: PopupAnchor, size: (u32, u32)) -> Self {
        Self {
            parent,
            anchor,
            side: PopupSide::default(),
            offset: (0.0, 0.0),
            size,
            grab: true,
        }
    }

    /// The same popup with no grab, which is what makes it a tooltip rather than a menu.
    #[must_use]
    pub fn passive(mut self) -> Self {
        self.grab = false;
        self
    }

    /// The same popup on the other side of its anchor.
    #[must_use]
    pub fn side(mut self, side: PopupSide) -> Self {
        self.side = side;
        self
    }

    /// The same popup with a gap between it and its anchor.
    #[must_use]
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = (x, y);
        self
    }
}

/// One popup a view has asked the loop for: the surface, and what to draw in it.
///
/// A view cannot make a surface, for the same reason it cannot make a window — the loop holds the
/// platform. So the ask is a value it queues, and the loop is what turns it into a popup.
///
/// The content is a factory rather than built elements because the popup is laid out in a tree of its
/// own. It is built *into the parent window's runtime*, which is the whole point: a menu item reads
/// the page's signals, and a `Delete` item writes them.
#[derive(Clone)]
pub struct PopupAsk {
    /// What the host is asked for. Its `parent` is the window the popup hangs off and dies with.
    pub request: PopupRequest,
    /// What to draw. Built with the parent's runtime ambient, in a scope of its own.
    pub root: RootFactory,
    /// The node in the parent's tree that asked, packed, or `0` for a popup asked imperatively.
    ///
    /// A marker is what lets the loop answer "is the thing that wanted this surface still there?" —
    /// the branch that declared the tag unmounts, its marker goes with it, and the popup goes too. An
    /// imperative ask has no marker and therefore lives until it is dismissed or its window closes.
    pub marker: u64,
    /// What to tell the app when the surface is dismissed from outside — a click elsewhere, a
    /// compositor that took it away. Without it the state that mounted the popup stays true and the
    /// app cannot be reopened coherently.
    pub dismiss: Option<std::rc::Rc<dyn Fn()>>,
}

impl PopupAsk {
    /// An ask for `content` in a surface placed as `request` says, with no marker and no dismissal.
    #[must_use]
    pub fn new(request: PopupRequest, content: impl Fn() -> crate::dsl::Element + 'static) -> Self {
        Self {
            request,
            root: std::rc::Rc::new(content),
            marker: 0,
            dismiss: None,
        }
    }

    /// An ask whose content is a factory that already exists.
    ///
    /// The leaf builds its root once — it is a snapshot of the elements the author wrote, flattened in
    /// their own scope — and every ask from it holds the same handle.
    #[must_use]
    pub fn from_root(request: PopupRequest, root: RootFactory) -> Self {
        Self {
            request,
            root,
            marker: 0,
            dismiss: None,
        }
    }

    /// The same ask, tied to the node that declared it.
    #[must_use]
    pub fn at_node(mut self, marker: u64) -> Self {
        self.marker = marker;
        self
    }

    /// The same ask, with something to tell the app when it is dismissed from outside.
    #[must_use]
    pub fn on_dismiss(mut self, dismiss: impl Fn() + 'static) -> Self {
        self.dismiss = Some(std::rc::Rc::new(dismiss));
        self
    }
}

impl Windows {
    /// Records what the host said about popup surfaces, once, when it is first borrowed.
    ///
    /// The loop is the only place a [`Host`](super::host::Host) exists, and the DSL is the only place
    /// that has to know the answer before it declares anything — so the answer is copied here rather
    /// than asked for twice. It is written before the first frame is built, which is why a view can
    /// read it while it reconciles.
    pub fn set_popup_surfaces(&self, surfaces: bool) {
        self.popup_surfaces.set(surfaces);
    }

    /// Whether a `<popup>` should ask for a surface of its own.
    ///
    /// `false` — the default, and what a host that writes nothing answers — means the tag paints
    /// itself as an overlay inside its window instead, which holds it inside the window but does not
    /// make it disappear.
    #[must_use]
    pub fn popup_surfaces(&self) -> bool {
        self.popup_surfaces.get()
    }
}

impl WindowHandle {
    /// Asks the loop for a popup over this window, answering whether it could be asked.
    ///
    /// The content is *not* built here: it is a factory, built by the loop into this window's runtime
    /// when the surface exists. So a menu item's handler reads and writes the page's own signals, and
    /// the closure may capture them freely — it runs in the same graph they belong to.
    ///
    /// The parent is this window's, whatever `request` said: a popup built into another window's
    /// signals is not a popup, it is a second app wearing a menu's clothes.
    ///
    /// The answer is `false` in the two cases where nothing will come of it, rather than a silent
    /// no-op. One is a runtime no window owns — a view painted by a test or a tool with no event loop
    /// behind it. The other is a host with no popup path: the ask would be drained and dropped, and
    /// this door has no tree to fall back into the way a declarative `<popup>` does, so the honest
    /// answer is that the popup did not open. Write the tag when it must work on every host.
    pub fn popup(&self, request: PopupRequest, content: impl Fn() -> crate::dsl::Element + 'static) -> bool {
        let Some(parent) = self.window_id() else {
            tracing::warn!(
                "riode: a popup was asked for in a runtime no app booted; nothing can place it"
            );
            return false;
        };
        let hub = self.hub();
        if !hub.popup_surfaces() {
            tracing::warn!(
                "riode: this host makes no popup surfaces; an imperative popup cannot be drawn \
                 inside the window the way `<popup>` can, so nothing opened"
            );
            return false;
        }
        hub.request_popup(PopupAsk::new(PopupRequest { parent, ..request }, content));
        true
    }
}

#[path = "popup_tests.rs"]
#[cfg(test)]
mod popup_tests;
