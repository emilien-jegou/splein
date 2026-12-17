// Responsibility: The board — the input that moves the camera, the shapes and the selection, and the
// composition of the three layers it holds.

//! The board is the canvas tester, so it is built the way the crate is heading: a `Camera` value, a
//! `<plane camera=camera>` that projects what is inside it, and children placed in **world** units
//! under that plane. The conversions are still the demo's own — there is no view that answers "where
//! on screen", and no `<node>` to take a world position — but the projection is not. The shapes of the
//! calls are the ones the spec freezes: a camera operation takes the camera it replaces
//! (`camera.set(c.zoom_at(point, factor))`), so consecutive wheel notches compose.
//!
//! Six interactions, and nothing else: create, select, move, resize, pan/zoom, and reset. A drag on
//! the background pans; a drag on a shape moves it; a drag on a corner handle resizes it; a wheel
//! notch zooms at the pointer; shift+wheel pans. Every one of them writes a camera or a rectangle and
//! then stops — no mode, no tool state to get stuck in.

use std::rc::Rc;

use riode::prelude::*;

use super::chrome::*;
use super::controls::*;
use super::drag::*;
use super::edit::Resize;
use super::grid::*;
use super::selection::*;
use super::shapes::*;
use super::world::*;
use super::zoom::*;

/// The board. Holds nothing of its own: every signal is the page's, so the zoom bar and the picker
/// drive the same camera the canvas reads.
#[component]
pub fn Board(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    picker: Signal<bool>,
    hover: Signal<usize>,
) -> impl IntoElement {
    let board: riode::dsl::ElementRef = use_ref();
    // What the shape drag began from, and the world point it held — see `Grab`.
    let grab = use_signal(None::<Grab>);
    // The one handle the wheel, the pinch and the two buttons share: they all scale the view about a
    // point, and the point is the only thing that differs.
    let zoom = use_zoom(camera);
    // The resize in flight: which shape, and the world corner holding still under it.
    let resizing = use_signal(None::<Resize>);
    // The next shape id. A counter, not the list length: a shape that leaves must not hand its
    // identity to the next one placed, or the keyed list would treat it as the same row.
    let next_id = use_signal(0u64);

    // A picked shape lands behind the middle of the board, so it arrives where the eye already is
    // rather than at the world origin, which may be far off screen. Computed here because the board's
    // own box is what "middle" is measured from.
    let place = {
        let board = board.clone();
        move |kind: ShapeKind| {
            let middle = board
                .rect()
                .map_or(Point::ZERO, |r| Point::new(r.width * 0.5, r.height * 0.5));
            let at = camera.get().to_world(middle);
            let mut placed = 0;
            let id = next_id.get();
            next_id.set(id + 1);
            shapes.update(|list| {
                list.push(Placed::at(id, kind, at.x, at.y));
                placed = list.len() - 1;
            });
            selected.set(Some(placed));
            picker.set(false);
        }
    };

    view! {
        <g key="board" w="fill" h="fill" clip fill=CANVAS ref=board.clone()>
            <DotGrid camera=camera />
            <World
                camera=camera
                shapes=shapes
                selected=selected
                grab=grab
                zoom=zoom.clone()
                board=board.clone()
            />
            <Selection
                camera=camera
                shapes=shapes
                selected=selected
                resizing=resizing
                board=board.clone()
            />
            <AddShape picker=picker hover=hover on-pick={Rc::new(place.clone()) as Rc<dyn Fn(ShapeKind)>} />
            <ZoomBar camera=camera board=board.clone() shapes=shapes selected=selected zoom=zoom />
        </g>
    }
}
