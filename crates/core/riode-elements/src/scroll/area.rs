// Responsibility: `ScrollArea` — what a viewport publishes to its content subtree: where it is
// looking, how far it may go, and the two commands a descendant needs to move it.

use super::axes::ScrollAxes;
use super::handle::ScrollHandle;
use super::report::ScrollOffsets;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::hooks::use_effect_post_layout;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{use_signal, Context, Provided, Signal};
use std::rc::Rc;

/// The context identity a viewport publishes under. One per crate, so every `<scroll>` provides the
/// same channel and a consumer reads the nearest enclosing one.
pub const SCROLL_AREA: &str = "riode::scroll::area";

/// The context handle for [`SCROLL_AREA`]. Built per use rather than held in a `static`: the identity
/// is the string, and a `static` would demand `ScrollArea: Sync` to hold its type marker.
fn area_context() -> Context<ScrollArea> {
    Context::with_id(SCROLL_AREA)
}

/// What a [`super::ScrollView`] publishes to everything inside it.
///
/// A viewport is the only thing that knows where it is looking; a virtualiser is the only thing that
/// knows what the indices mean. Publishing the first lets the second be a plain child instead of a
/// sibling that has to be handed the viewport's handle — which is the manual thread this replaces.
///
/// Every field is live: reading one inside a subscriber (a handler, an effect, a segment builder)
/// subscribes, so a surface bound to it tracks the viewport without a poll.
#[derive(Clone)]
pub struct ScrollArea {
    /// Which channels this viewport moves along.
    pub axes: ScrollAxes,
    /// Content-space rect currently in view: its origin is the offset, its size the viewport's.
    ///
    /// This is the rect a window asks *what indices are on screen*: subtract a track's start and the
    /// visible rows fall out of the track table.
    pub visible: Signal<ResolvedRect>,
    /// The clipped viewport box, in window space — for anything that must line up with the pane
    /// rather than with the content.
    pub viewport: Signal<ResolvedRect>,
    /// Both channels' landed offsets.
    pub offset: Signal<ScrollOffsets>,
    /// Both channels' largest legal offset. Zero on a channel that does not move.
    pub max: Signal<ScrollOffsets>,
    /// Brings a content-space rect into view, keeping `margin` px of air. `false` when it was already
    /// inside the band or the viewport has not measured yet.
    ///
    /// The `bool` is `smooth`: `true` glides the offset like [`ScrollHandle::reveal`],
    /// `false` lands immediately. It used to be pinned to `false` here, so the only
    /// reveal a *child* could reach always jumped while the handle's glided.
    pub reveal: Rc<dyn Fn(ResolvedRect, f32, bool) -> bool>,
    /// Places both channels at once, cancelling any smooth scroll in flight.
    pub scroll_to: Rc<dyn Fn(ScrollOffsets)>,
}

impl ScrollArea {
    /// Where `rect` has to land to sit inside the viewport with `margin` px of air, or `None` when it
    /// already does.
    ///
    /// Pure arithmetic over the published signals, so a consumer can decide for itself whether to ask
    /// the viewport to move at all.
    pub fn goal(&self, rect: ResolvedRect, margin: f32) -> Option<ScrollOffsets> {
        let view = self.visible.get();
        let mut goal = self.offset.get();
        let mut moved = false;
        if rect.y < view.y + margin {
            goal.y = rect.y - margin;
            moved = true;
        } else if rect.y + rect.height > view.y + view.height - margin {
            goal.y = rect.y + rect.height - view.height + margin;
            moved = true;
        }
        if rect.x < view.x + margin {
            goal.x = rect.x - margin;
            moved = true;
        } else if rect.x + rect.width > view.x + view.width - margin {
            goal.x = rect.x + rect.width - view.width + margin;
            moved = true;
        }
        moved.then_some(goal)
    }
}

/// A read of the nearest enclosing viewport's [`ScrollArea`], for use as a component prop.
///
/// A lazy marker, not a value: bind it into props and it resolves against the retained ancestor chain
/// during node evaluation, where a provider is reachable. A component body has no node, so there is
/// deliberately no body-readable form — the marker is the whole API.
pub fn scroll_area() -> Prop<ScrollArea> {
    Prop::Context(area_context().get())
}

/// Installs the publisher for one viewport and returns the area plus the grant that carries it.
///
/// The grant goes on the viewport box itself, so everything it contains — the scrolled content, a
/// pinned band, a thumb — resolves the same area, and nothing outside it does. The post-layout reader
/// is the one place this module touches layout, and it writes only when a value actually changed.
pub(crate) fn install_scroll_area(
    handle: &ScrollHandle,
    viewport: &ElementRef,
    axes: ScrollAxes,
) -> (ScrollArea, Provided) {
    let viewport_sig = use_signal(ResolvedRect::ZERO);
    let visible_sig = use_signal(ResolvedRect::ZERO);
    let offset_sig = use_signal(ScrollOffsets::default());
    let max_sig = use_signal(ScrollOffsets::default());
    {
        let vp = viewport.clone();
        let (x, y) = (handle.x.clone(), handle.y.clone());
        use_effect_post_layout(move |_dt| {
            let Some(rect) = vp.rect() else {
                return;
            };
            viewport_sig.set_if_changed(rect);
            let offset = ScrollOffsets {
                x: x.offset.get(),
                y: y.offset.get(),
            };
            offset_sig.set_if_changed(offset);
            max_sig.set_if_changed(ScrollOffsets {
                x: x.max.get(),
                y: y.max.get(),
            });
            visible_sig.set_if_changed(ResolvedRect::new(
                offset.x,
                offset.y,
                rect.width,
                rect.height,
            ));
        });
    }
    let area = ScrollArea {
        axes,
        visible: visible_sig,
        viewport: viewport_sig,
        offset: offset_sig,
        max: max_sig,
        reveal: {
            let handle = handle.clone();
            Rc::new(move |rect: ResolvedRect, margin: f32, smooth: bool| {
                handle.reveal(rect, margin, smooth)
            })
        },
        scroll_to: {
            let handle = handle.clone();
            Rc::new(move |at: ScrollOffsets| handle.scroll_to_xy(at.x, at.y))
        },
    };
    let grant = area_context().provide(use_signal(area.clone()));
    (area, grant)
}
