// Responsibility: Example-level virtualisation — the components an app writes on top of the published
// `ScrollArea`, which is exactly what `riode-elements` does not ship.

#![allow(clippy::too_many_arguments)] // Component props expose the window configuration.

use riode::dsl::element::Element;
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

/// The one-axis virtual list: rows windowed, each row filling the viewport's width.
///
/// Three lines of substance — a track table, a window, a segment. The window sizes the box it stands
/// in, and that stated size *is* the scroll extent: the viewport measures it and derives `max` from
/// it, so nothing here talks to the scroll engine.
#[component]
pub fn VirtualList(
    cell: CellFn,
    track: Option<ScrollTrack>,
    len: Option<usize>,
    area: Option<Prop<ScrollArea>>,
) -> impl IntoElement {
    let area = area.unwrap_or_else(scroll_area).evaluate();
    let track = track.unwrap_or_else(|| ScrollTrack::uniform(36.0));
    let mut window = ScrollWindow::rows(area, track);
    if let Some(len) = len {
        window = window.span(0..len);
    }
    let height = window.height();
    let cells = window.segment({
        let cell = cell.clone();
        move |row, _col| (cell.0)(row, 0)
    });
    view! { <g w="fill" h={height} /> }.child_segments(vec![cells])
}

/// The two-axis virtual sheet: rows and columns windowed independently, so the columns are never
/// mounted wholesale inside a row — the thing a `<for>` per row cannot express at sheet scale.
#[component]
pub fn VirtualTable(
    cell: CellFn,
    rows: Option<ScrollTrack>,
    cols: Option<ScrollTrack>,
    len_rows: Option<usize>,
    len_cols: Option<usize>,
    area: Option<Prop<ScrollArea>>,
) -> impl IntoElement {
    let area = area.unwrap_or_else(scroll_area).evaluate();
    let row_track = rows.unwrap_or_else(|| ScrollTrack::uniform(36.0));
    let col_track = cols.unwrap_or_else(|| ScrollTrack::uniform(160.0));
    let window = ScrollWindow::cells(area, row_track, col_track).spans(
        len_rows.map_or_else(Span::open, |len| Span::from(0..len)),
        len_cols.map_or_else(Span::open, |len| Span::from(0..len)),
    );
    let (height, width) = (window.height(), window.width());
    let cells = window.segment(move |row, col| (cell.0)(row, col));
    view! { <g w={width} h={height} /> }.child_segments(vec![cells])
}
