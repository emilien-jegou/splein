// Responsibility: `ScrollWindow` — the index range a viewport is showing over one or two track axes,
// the extent a content box must state, and the reach notification a prefetching app listens for.

use super::area::ScrollArea;
use super::tracks::ScrollTrack;
use riode_core::dsl::element::Element;
use riode_core::dsl::ChildSegment;
use riode_core::foundation::ResolvedRect;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::hooks::{current_scope, no_scope};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod range;
mod reach;
mod segment;

#[cfg(test)]
#[path = "scope_tests.rs"]
mod scope_tests;

use range::{clamp_range, index_range};

mod units;

use units::{axis_extent, wire_eaten, AxisExtent};

/// A scroll extent as the `f32` a computed property publishes.
///
/// An extent arrives as `f64` from the track and is drawn as `f32`: the narrowing is the
/// grammar's own precision, stated once instead of at each of the two axes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
fn extents(value: f64) -> f32 {
    value as f32
}

pub use units::{Coord, CoordRange, Edge, Grow, Reach, Span};

/// Says the sized-wrapper mistake once, if the viewport's measurement contradicts the window's claim.
///
/// Silent otherwise: the content still scrolls, `max` is short, the tail is unreachable, and nothing
/// in the frame says why (see `units::wire_eaten` for the rule). Once per window, because the answer
/// cannot change without the tree being rebuilt.
fn report_eaten_wire(
    spec: &Spec,
    stated: (f64, f64),
    visible: ResolvedRect,
    warned: &Cell<bool>,
) {
    if warned.get() {
        return;
    }
    let max = spec.area.max.get();
    let (rows, cols) = stated;
    let rows_eaten = wire_eaten(rows, max.y, visible.height);
    let cols_eaten = spec.cols.is_some() && wire_eaten(cols, max.x, visible.width);
    if !(rows_eaten || cols_eaten) {
        return;
    }
    warned.set(true);
    riode_core::runtime::frame_trace::event(
        "scroll.extent",
        format_args!(
            "stated={rows:.0}x{cols:.0} measured={:.0}x{:.0} — the content box the viewport measured \
             is not the window's, so the stated extent never arrived (drop the sized wrapper)",
            f64::from(max.y) + f64::from(visible.height),
            f64::from(max.x) + f64::from(visible.width),
        ),
    );
}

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
    extent: Computed<(f64, f64)>,
    window: Computed<CoordRange>,
    visible: Computed<CoordRange>,
    height: Computed<f32>,
    width: Computed<f32>,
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
        })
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
        self.extent.get()
    }

    /// The mounted indices, overscan included — what the segment builds.
    pub fn range(&self) -> CoordRange {
        self.window.get()
    }

    /// The visible indices, overscan excluded — for a status line or a minimap.
    pub fn visible(&self) -> CoordRange {
        self.visible.get()
    }

    /// The height the content box must state, in content pixels. For an open row axis this is the
    /// ratcheted extent, which is what lets the viewport keep scrolling.
    pub fn height(&self) -> Computed<f32> {
        self.height.clone()
    }

    /// The width the content box must state, in content pixels.
    pub fn width(&self) -> Computed<f32> {
        self.width.clone()
    }

    /// Materialises the window into a drain-time child segment.
    pub fn segment(&self, build: impl Fn(usize, usize) -> Element + 'static) -> ChildSegment {
        segment::segment(Rc::clone(&self.spec), self.window.clone(), build)
    }

    fn new(spec: Spec) -> Self {
        let Some(scope) = current_scope() else {
            no_scope()
        };
        let runtime = scope.runtime();
        let spec = Rc::new(RefCell::new(spec));
        let claimed = Rc::new(Cell::new((0.0f64, 0.0f64)));
        let warned = Rc::new(Cell::new(false));
        let extent = {
            let spec = Rc::clone(&spec);
            let claimed = Rc::clone(&claimed);
            let warned = Rc::clone(&warned);
            Computed::new(runtime.clone(), move || {
                let spec = spec.borrow();
                let visible = spec.area.visible.get();
                let (claimed_rows, claimed_cols) = claimed.get();
                let rows = axis_extent(AxisExtent {
                    track: &spec.rows,
                    span: spec.row_span,
                    offset: visible.y as f64,
                    viewport: visible.height as f64,
                    grow: spec.grow,
                    lead: spec.lead,
                    claimed: claimed_rows,
                });
                let cols = match &spec.cols {
                    Some(track) => axis_extent(AxisExtent {
                        track,
                        span: spec.col_span,
                        offset: visible.x as f64,
                        viewport: visible.width as f64,
                        grow: spec.grow,
                        lead: spec.lead,
                        claimed: claimed_cols,
                    }),
                    None => visible.width as f64,
                };
                claimed.set((rows, cols));
                report_eaten_wire(&spec, (rows, cols), visible, &warned);
                (rows, cols)
            })
        };
        let window = {
            let spec = Rc::clone(&spec);
            Computed::new(runtime.clone(), move || {
                let spec = spec.borrow();
                let visible = spec.area.visible.get();
                CoordRange {
                    rows: clamp_range(
                        index_range(&spec.rows, visible.y as f64, visible.height as f64, spec.overscan),
                        spec.row_span,
                    ),
                    cols: match &spec.cols {
                        Some(track) => clamp_range(
                            index_range(track, visible.x as f64, visible.width as f64, spec.overscan),
                            spec.col_span,
                        ),
                        None => 0..1,
                    },
                }
            })
        };
        let visible_range = {
            let spec = Rc::clone(&spec);
            Computed::new(runtime.clone(), move || {
                let spec = spec.borrow();
                let visible = spec.area.visible.get();
                CoordRange {
                    rows: clamp_range(
                        index_range(&spec.rows, visible.y as f64, visible.height as f64, 0),
                        spec.row_span,
                    ),
                    cols: match &spec.cols {
                        Some(track) => {
                            clamp_range(index_range(track, visible.x as f64, visible.width as f64, 0), spec.col_span)
                        }
                        None => 0..1,
                    },
                }
            })
        };
        let height = {
            let extent = extent.clone();
            Computed::new(runtime.clone(), move || extents(extent.get().0))
        };
        let width = Computed::new(runtime, {
            let extent = extent.clone();
            move || extents(extent.get().1)
        });
        Self {
            spec,
            extent,
            window,
            visible: visible_range,
            height,
            width,
        }
    }
}

