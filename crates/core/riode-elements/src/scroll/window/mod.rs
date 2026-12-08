// Responsibility: `ScrollWindow` — the index range a viewport is showing over one or two track axes,
// the extent a content box must state, and the reach notification a prefetching app listens for.

use super::area::ScrollArea;
use super::tracks::ScrollTrack;
use riode_core::dsl::element::Element;
use riode_core::dsl::ChildSegment;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::hooks::{current_scope, no_scope};
use std::cell::RefCell;
use std::rc::Rc;

mod derived;
mod extent;
mod range;
mod reach;
mod segment;

#[cfg(test)]
#[path = "scope_tests.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "origin_tests.rs"]
mod origin_tests;

mod units;

use derived::Derived;

pub use extent::{open_extent, ExtentAxis};
pub use units::{Coord, CoordRange, Edge, Grow, Reach, Span};

/// The window configuration, kept behind a `RefCell` so the fluent builders can run after the
/// computeds exist rather than rebuilding them.
struct Spec {
    area: ScrollArea,
    rows: ScrollTrack,
    cols: Option<ScrollTrack>,
    row_span: Span,
    col_span: Span,
    overscan: usize,
    grow: Grow,
    lead: f32,
    origin: (f32, f32),
}

/// What one viewport is showing, over one or two axes, derived from its [`ScrollArea`] and a
/// [`ScrollTrack`] per axis.
///
/// The window is a `Computed`, not a ticker: it re-evaluates when the area's visible rect changes,
/// which is the frame the offset landed in, so a scrolled window and the cells it mounts are never a
/// frame apart. Build it in a component body (it needs a reactive scope) and use it from a segment —
/// [`ScrollWindow::segment`] is the only sanctioned way to turn it into children, because reading it
/// in a body would make the cells a rebuild dependency instead of a frame one.
pub struct ScrollWindow {
    spec: Rc<RefCell<Spec>>,
    runtime: Rc<RefCell<ReactiveRuntime>>,
    derived: RefCell<Option<Derived>>,
}

impl ScrollWindow {
    /// A one-axis window over rows: the vertical list.
    pub fn rows(area: ScrollArea, rows: ScrollTrack) -> Self {
        Self::new(Spec {
            area,
            rows,
            cols: None,
            row_span: Span::open(),
            col_span: Span::bounded(1),
            overscan: 2,
            grow: Grow::Page,
            lead: 1.0,
            origin: (0.0, 0.0),
        })
    }

    /// A one-axis window over columns: the horizontal strip.
    pub fn columns(area: ScrollArea, cols: ScrollTrack) -> Self {
        Self::new(Spec {
            area,
            rows: ScrollTrack::uniform(1.0),
            cols: Some(cols),
            row_span: Span::bounded(1),
            col_span: Span::open(),
            overscan: 1,
            grow: Grow::Page,
            lead: 1.0,
            origin: (0.0, 0.0),
        })
    }

    /// A two-axis window: the sheet, the canvas, the wide table.
    pub fn cells(area: ScrollArea, rows: ScrollTrack, cols: ScrollTrack) -> Self {
        Self::new(Spec {
            area,
            rows,
            cols: Some(cols),
            row_span: Span::open(),
            col_span: Span::open(),
            overscan: 1,
            grow: Grow::Page,
            lead: 1.0,
            origin: (0.0, 0.0),
        })
    }

    /// Where index 0 sits in content pixels, for a coordinate space that does not begin at the
    /// content's top-left.
    ///
    /// A canvas whose coordinates go negative has dead space above and to the left of its index 0,
    /// so the placement of the tiles and the reading of the offset disagree unless the window is told
    /// about it. The builder must do both halves: the group holding the cells states
    /// `scroll-offset-x={-dx}` / `scroll-offset-y={-dy}` — a paint translation, so the layout box
    /// keeps the extent the viewport derives `max` from — and the window is told the same `(dx, dy)`
    /// here. Without both, the translation draws the right pixels over the wrong cells.
    ///
    /// [`ScrollWindow::extent`], [`ScrollWindow::height`] and [`ScrollWindow::width`] are then
    /// measured *from the origin*: they are the canvas's own extent, and a box that has to cover the
    /// dead space too adds it back.
    pub fn origin(self, dx: f32, dy: f32) -> Self {
        self.spec.borrow_mut().origin = (dx, dy);
        self
    }

    /// How many whole tracks to mount beyond the visible window, per axis.
    pub fn overscan(self, cells: usize) -> Self {
        self.spec.borrow_mut().overscan = cells;
        self
    }

    /// The growth quantum of an open axis.
    pub fn grow(self, how: Grow) -> Self {
        self.spec.borrow_mut().grow = how;
        self
    }

    /// How far ahead of the viewport the reach band starts, in viewports.
    pub fn lead(self, viewports: f32) -> Self {
        self.spec.borrow_mut().lead = viewports;
        self
    }

    /// Bounds the row axis: `{..}` (the default), `{0..len}`, or `{n..}`.
    pub fn span(self, rows: impl Into<Span>) -> Self {
        self.spec.borrow_mut().row_span = rows.into();
        self
    }

    /// Bounds both axes.
    pub fn spans(self, rows: impl Into<Span>, cols: impl Into<Span>) -> Self {
        let mut spec = self.spec.borrow_mut();
        spec.row_span = rows.into();
        spec.col_span = cols.into();
        drop(spec);
        self
    }

    /// The extent each axis reported, in content pixels: the ratcheted value on an open axis.
    pub fn extent(&self) -> (f64, f64) {
        self.derived().extent.get()
    }

    /// The mounted indices, overscan included — what the segment builds.
    pub fn range(&self) -> CoordRange {
        self.derived().window.get()
    }

    /// The visible indices, overscan excluded — for a status line or a minimap.
    pub fn visible(&self) -> CoordRange {
        self.derived().visible.get()
    }

    /// The height the content box must state, in content pixels. For an open row axis this is the
    /// ratcheted extent, which is what lets the viewport keep scrolling.
    pub fn height(&self) -> Computed<f32> {
        self.derived().height
    }

    /// The width the content box must state, in content pixels.
    pub fn width(&self) -> Computed<f32> {
        self.derived().width
    }

    /// Materialises the window into a drain-time child segment.
    pub fn segment(&self, build: impl Fn(usize, usize) -> Element + 'static) -> ChildSegment {
        let window = self.derived().window;
        segment::segment(Rc::clone(&self.spec), window, build)
    }

    /// The mounted cells as elements, read from the area *now* — for a builder that resolved the
    /// area itself.
    ///
    /// [`Self::segment`] is the same cells behind a [`ChildSegment`], memoised from the derivations
    /// this window made when it was first read. That is wrong for a window built inside a segment
    /// closure, which is the only place a context prop can be read: a segment re-runs because of the
    /// reads *it* makes, and a derivation created inside the drain is disposed with it, taking the
    /// subscription with it — the segment then never re-runs and the cells freeze on the window they
    /// were born with. Reading the area here puts the subscription where it belongs, on the segment.
    pub fn mounted(&self, build: impl Fn(usize, usize) -> Element) -> Vec<Element> {
        segment::cells(Rc::clone(&self.spec), None, build)
    }

    /// The derived state, built from the config as it stands on the first read and kept after.
    fn derived(&self) -> Derived {
        if let Some(derived) = self.derived.borrow().as_ref() {
            return derived.clone();
        }
        let derived = derived::derive(&self.spec, &self.runtime);
        *self.derived.borrow_mut() = Some(derived.clone());
        derived
    }

    fn new(spec: Spec) -> Self {
        let Some(scope) = current_scope() else {
            no_scope()
        };
        Self {
            spec: Rc::new(RefCell::new(spec)),
            runtime: scope.runtime(),
            derived: RefCell::new(None),
        }
    }
}
