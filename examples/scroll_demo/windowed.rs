// Responsibility: Example-level virtualisation — the components an app writes on top of the published
// `ScrollArea`, which is exactly what `riode-primitives` does not ship.

#![allow(clippy::too_many_arguments)] // Component props expose the window configuration.

use riode::dsl::element::Element;
use riode::dsl::ChildSegment;
use riode::prelude::*;
use std::rc::Rc;

/// A position builder: one index per moving axis, in `(row, col)` order.
#[derive(Clone)]
pub struct CellFn(pub Rc<dyn Fn(usize, usize) -> Element>);

impl<F: Fn(usize, usize) -> Element + 'static> From<F> for CellFn {
    fn from(build: F) -> Self {
        Self(Rc::new(build))
    }
}

/// A track's extent as the size a box states.
///
/// The box is what the viewport measures, so a bounded axis states its own extent from the track
/// table — no area, no node, nothing to read. An *open* axis cannot: its extent is the viewport's
/// ratchet, which only a read of the area produces, and a body has no node to read it from. So it is
/// stated as a prop instead (`open_extent`), which resolves where the node is evaluated.
fn bounded(extent: f64) -> Prop<Sizing> {
    Prop::Static(Sizing::of(Size::Fixed(px(extent))))
}

/// A length as the `f32` the layout grammar takes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
fn px(extent: f64) -> f32 {
    extent as f32
}

/// The window's cells, built where the viewport can be read.
///
/// A component body has no node, so a context prop is not readable there — `scroll_area()` is a
/// marker that resolves during node evaluation, and a segment builder is the place that happens.
/// So the window is built *in* the segment: the marker resolves, the window is derived from it, and
/// the cells come back for that drain. Evaluating the marker in a body instead turns the component
/// into a panic placeholder, which is what these components used to do.
///
/// The window is built per drain, not cached: its derivations are created inside the drain's scope,
/// which is disposed with it, so a window held across drains holds slots the runtime has already
/// reclaimed — and says so, loudly, with a stale-`SignalId` panic.
fn windowed(
    marker: Prop<ScrollArea>,
    config: impl Fn(ScrollArea) -> ScrollWindow + 'static,
    build: CellFn,
) -> ChildSegment {
    ChildSegment::Dynamic(Rc::new(move || {
        let window = config(marker.evaluate());
        window.mounted(|row, col| (build.0)(row, col))
    }))
}

/// The one-axis virtual list: rows windowed, each row filling the viewport's width.
///
/// Three lines of substance — a track table, a window, a segment. The box the cells sit in states the
/// extent the track table already knows (`len` tracks), and that stated size *is* the scroll extent:
/// the viewport measures it and derives `max` from it, so nothing here talks to the scroll engine.
#[component]
pub fn VirtualList(
    cell: CellFn,
    track: Option<ScrollTrack>,
    len: Option<usize>,
    area: Option<Prop<ScrollArea>>,
) -> impl IntoElement {
    let marker = area.unwrap_or_else(scroll_area);
    let track = track.unwrap_or_else(|| ScrollTrack::uniform(36.0));
    // A bounded axis states its own height; an open one states the prop that ratchets.
    let height = match len {
        Some(len) => bounded(track.total(len)),
        None => open_extent()
            .area(marker.clone())
            .track(track.clone())
            .axis(ExtentAxis::Rows)
            .origin(0.0)
            .call(),
    };
    let cells = windowed(
        marker,
        {
            let track = track.clone();
            move |area| match len {
                Some(len) => ScrollWindow::rows(area, track.clone()).span(0..len),
                None => ScrollWindow::rows(area, track.clone()),
            }
        },
        cell,
    );
    view! { <g w="fill" h=height /> }.child_segments(vec![cells])
}

/// The two-axis virtual sheet: rows and columns windowed independently, so the columns are never
/// mounted wholesale inside a row — the thing a `for` per row cannot express at sheet scale.
#[component]
pub fn VirtualTable(
    cell: CellFn,
    rows: Option<ScrollTrack>,
    cols: Option<ScrollTrack>,
    len_rows: usize,
    len_cols: usize,
    area: Option<Prop<ScrollArea>>,
) -> impl IntoElement {
    let marker = area.unwrap_or_else(scroll_area);
    let row_track = rows.unwrap_or_else(|| ScrollTrack::uniform(36.0));
    let col_track = cols.unwrap_or_else(|| ScrollTrack::uniform(160.0));
    let (height, width) = (px(row_track.total(len_rows)), px(col_track.total(len_cols)));
    let cells = windowed(
        marker,
        {
            let (rows, cols) = (row_track.clone(), col_track.clone());
            move |area| {
                ScrollWindow::cells(area, rows.clone(), cols.clone())
                    .spans(0..len_rows, 0..len_cols)
            }
        },
        cell,
    );
    view! { <g w=width h=height /> }.child_segments(vec![cells])
}

/// The canvas: a two-axis tile grid whose coordinates may be negative.
///
/// Three numbers decide where a cell lands, and they have to agree. The **content box** is what the
/// viewport measures and derives `max` from, so it has to cover the canvas *and* the dead space that
/// makes coordinates below index 0 reachable. The **paint translation** moves the cells into that
/// box (`scroll_offset_x`/`_y` are paint-only, so they move pixels and not layout). The **window
/// origin** tells the index arithmetic where index 0 sits inside the box. State two of the three and
/// the canvas draws the right pixels over the wrong cells — the reason `ScrollWindow::origin` exists
/// instead of a second `ScrollArea`.
///
/// `pad` is per axis and sits above and left of index 0, so a canvas opened at content 0 starts at
/// coordinate `-pad / tile`. Nothing re-lays-out when the coordinate crosses zero: the canvas is one
/// window at every offset, and the box never changes size.
#[component]
pub fn TileCanvas(
    cell: CellFn,
    tile: Option<f32>,
    rows: usize,
    cols: usize,
    pad: Option<f32>,
    area: Option<Prop<ScrollArea>>,
) -> impl IntoElement {
    let marker = area.unwrap_or_else(scroll_area);
    let tile = tile.unwrap_or(48.0);
    let pad = pad.unwrap_or(0.0);
    let grid = ScrollTrack::uniform(tile);
    // The box that has to be measured is the dead space plus the whole grid.
    let height = px(grid.total(rows)) + pad;
    let width = px(grid.total(cols)) + pad;
    let cells = windowed(
        marker,
        {
            let grid = grid.clone();
            move |area| {
                ScrollWindow::cells(area, grid.clone(), grid.clone())
                    .spans(0..rows, 0..cols)
                    .origin(pad, pad)
            }
        },
        cell,
    );
    // The cells land in the canvas's own space; this is the half that moves them into the box.
    let origin_back = -pad;
    let content = view! {
        <col absolute=true isolate-children=true
            scroll-offset-x=origin_back scroll-offset-y=origin_back />
    }
    .child_segments(vec![cells]);
    view! { <g w=width h=height>{content}</g> }
}
