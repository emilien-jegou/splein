// Responsibility: The `<popup>` element — a surface of its own, asked of the loop, showing one box.

use std::rc::Rc;

use super::CoreProps;
use super::children::{ChildSegment, flatten_segments};
use super::element::{Element, ElementNode, IntoElement};
use super::imports::*;
use super::reconcile_ctx::ReconcileCtx;
use super::super::app::popup::{PopupAnchor, PopupAsk, PopupRequest, PopupSide};

/// Starts a `<popup …>` from RSX.
///
/// The tag is the declarative half of `roadmap/platforms.md`'s popup item: what the DSL says is *a
/// surface showing this box*, and the loop is what makes the surface. Presence is the DSL's own
/// control flow, so a menu is `if menu.open { <popup …> … </popup> }` and nothing here owns an
/// `open` flag.
pub fn build() -> PopupBuilder {
    PopupBuilder {
        anchor: None,
        side: PopupSide::default(),
        offset: (0.0, 0.0),
        size: None,
        passive: false,
        segments: Vec::new(),
        dismiss: None,
    }
}

/// The in-progress `<popup>`: where it goes, how big it is, and what it shows.
///
/// Every setter is the attribute lowering of one RSX tag, so the builder is written by the macro
/// rather than by hand.
pub struct PopupBuilder {
    anchor: Option<PopupAnchor>,
    side: PopupSide,
    offset: (f32, f32),
    size: Option<(u32, u32)>,
    passive: bool,
    segments: Vec<ChildSegment>,
    dismiss: Option<Rc<dyn Fn()>>,
}

impl PopupBuilder {
    /// What the popup is placed against (`anchor={trigger}`), in the parent's logical coordinates.
    pub fn anchor(mut self, anchor: PopupAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }

    /// Which edge of the anchor it sits against (`side="below"`).
    pub fn side(mut self, side: impl Into<PopupSide>) -> Self {
        self.side = side.into();
        self
    }

    /// How far the popup sits from its anchor, in logical points (`shift=(0, -8)`).
    ///
    /// Not `offset=`: that spelling belongs to a scroll viewport's paint shift, and the grammar refuses
    /// it on anything else rather than letting two ideas share one word.
    pub fn shift(mut self, shift: (f32, f32)) -> Self {
        self.offset = shift;
        self
    }

    /// The surface size, in logical points (`w=240 h=180`).
    ///
    /// One size, because a surface has one rectangle, and stated rather than measured because the
    /// surface has to exist before its content can be laid out in it.
    pub fn w(mut self, width: u32) -> Self {
        self.size = Some((width, self.size.map_or(0, |size| size.1)));
        self
    }

    /// The surface height — the other half of [`Self::w`].
    pub fn h(mut self, height: u32) -> Self {
        self.size = Some((self.size.map_or(0, |size| size.0), height));
        self
    }

    /// A popup that does not take the seat (`passive`), which is what makes a tooltip a tooltip.
    pub fn passive(mut self) -> Self {
        self.passive = true;
        self
    }

    /// What to do when the surface is dismissed from outside (`dismiss={move |_| menu.set(false)}`).
    ///
    /// A grab is the compositor's: a click elsewhere takes the popup away without asking this view, so
    /// without this the signal that mounted the tag would stay `true` and the menu could not reopen.
    pub fn dismiss(mut self, dismiss: impl Fn() + 'static) -> Self {
        self.dismiss = Some(Rc::new(dismiss));
        self
    }

    /// The children, as segments, in source order (`<if>`, `<for>`, elements).
    ///
    /// Kept as segments rather than flattened here: they belong to the authoring scope, and that
    /// scope's hooks and signal reads are what the content runs on.
    pub fn child_segments(mut self, segments: Vec<ChildSegment>) -> Self {
        self.segments = segments;
        self
    }
}

impl IntoElement for PopupBuilder {
    fn into_element(self) -> Element {
        Element::new(PopupElement {
            anchor: self.anchor,
            side: self.side,
            offset: self.offset,
            size: self.size,
            passive: self.passive,
            segments: self.segments,
            dismiss: self.dismiss,
        })
    }
}

/// A `<popup>`: a claim token in the parent's tree, and the box the loop puts on a surface.
struct PopupElement {
    anchor: Option<PopupAnchor>,
    side: PopupSide,
    offset: (f32, f32),
    size: Option<(u32, u32)>,
    passive: bool,
    segments: Vec<ChildSegment>,
    dismiss: Option<Rc<dyn Fn()>>,
}

impl ElementNode for PopupElement {
    fn key(&self) -> Option<Key> {
        None
    }

    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let (runtime, arena, _router) = ctx.parts_mut();
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        // The marker owns no content and must not claim a slot — the same reasoning `<portal>` states:
        // a flow child in a `<col gap=8>` would insert a blank row, and centring would count it.
        {
            let node = arena.get_mut(id);
            node.style.position = Position::Absolute;
            node.style.hit_test = HitTest::Passthrough;
        }
        arena.mark_dirty(id, DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT);
        // Asked once, at the moment this marker is made. A rebuild of the enclosing component finds
        // `existing` and asks for nothing: the surface is already up, and the content it shows is its
        // own engine's tree from then on.
        if existing.is_some() {
            return id;
        }
        let (Some(anchor), Some(size)) = (self.anchor, self.size) else {
            trace_incomplete();
            return id;
        };
        let hub = runtime.borrow().windows();
        let parent = runtime.borrow().window_id();
        let (Some(windows), Some(parent)) = (hub, parent) else {
            // A view with no app behind it — a headless probe, a tool. There is no loop to ask.
            return id;
        };
        let Some(root) = self.root(runtime) else {
            trace_incomplete();
            return id;
        };
        let request = PopupRequest::against(parent, anchor, size)
            .side(self.side)
            .offset(self.offset.0, self.offset.1);
        let request = if self.passive {
            request.passive()
        } else {
            request
        };
        // The marker is the ask's identity: the loop re-finds this node to answer "is what wanted
        // this surface still there?", and a branch that unmounts takes the popup with it.
        let mut ask = PopupAsk::from_root(request, root).at_node(id.packed());
        if let Some(dismiss) = &self.dismiss {
            let dismiss = Rc::clone(dismiss);
            ask = ask.on_dismiss(move || dismiss());
        }
        windows.request_popup(ask);
        id
    }
}

impl PopupElement {
    /// The one box the surface shows, as a factory the loop builds in the parent's runtime.
    ///
    /// One box, not a list: a surface *is* one rectangle, so a menu's content states its own layout —
    /// `<popup …><col gap=2> … </col></popup>` — instead of the tag choosing an axis for the author.
    fn root(&self, runtime: &Rc<RefCell<ReactiveRuntime>>) -> Option<Rc<dyn Fn() -> Element>> {
        let dynamic = self
            .segments
            .iter()
            .any(|segment| matches!(segment, ChildSegment::Dynamic(_)));
        let children = if dynamic {
            // A dynamic segment invokes builders, and a builder is a component body fragment: it needs
            // the ambient hook scope, exactly like a group's or a portal's children flattening does.
            super::super::reactive::Cx::new(Rc::clone(runtime))
                .enter(|| flatten_segments(&self.segments))
        } else {
            flatten_segments(&self.segments)
        };
        match children.as_slice() {
            [single] => {
                let box_ = single.clone();
                Some(Rc::new(move || box_.clone()))
            }
            _ => None,
        }
    }
}

/// A `<popup>` that cannot be asked for says which half is missing rather than showing nothing.
fn trace_incomplete() {
    tracing::error!(
        "riode: `<popup>` needs `anchor={{…}}`, `w=` and `h=`, and exactly one child box; rendering nothing"
    );
}

#[cfg(test)]
#[path = "popup_tests.rs"]
mod popup_tests;
