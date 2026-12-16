// Responsibility: The board — the input that moves the camera, the shapes and the selection, and the
// composition of the three layers it holds.

//! The board is the canvas tester, so it is built the way the crate is heading: a `Camera` value, a
//! transform written from it once (`world::projection`), and children placed in **world** units inside
//! the group that carries it. Nothing here is a special container yet — that is what `<plane>` will
//! become — so the camera is threaded by hand and the conversions are the demo's own. The shapes of
//! the calls are the ones the spec freezes: a camera operation takes the camera it replaces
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
use super::edit::Resize;
use super::grid::*;
use super::selection::*;
use super::shapes::*;
use super::world::*;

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
    // Where the shape being moved sat when its drag started; a step adds the gesture's displacement
    // to it, which is what keeps a long drag from accumulating rounding.
    let move_from = use_signal(None::<(f64, f64)>);
    // The resize in flight: which shape, and the world corner holding still under it.
    let resizing = use_signal(None::<Resize>);
    // The camera when a pan began.
    let pan_from = use_signal(None::<Camera>);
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

    let deselect = move |_: &PointerEvent| {
        selected.set(None);
        Propagation::Bubble
    };
    let pan_start = move |_: &DragInfo| pan_from.set(Some(camera.get()));
    let pan_step = move |event: &DragInfo| {
        if let Some(from) = pan_from.get() {
            camera.set(panned(from, event.delta));
        }
    };
    let wheel = {
        let board = board.clone();
        move |event: &WheelInfo| {
            let Some(rect) = board.rect() else {
                return;
            };
            let now = camera.get();
            if event.shift {
                camera.set(panned(now, Point::new(event.delta_x, event.delta_y)));
            } else {
                let at = Point::new(event.position.x - rect.x, event.position.y - rect.y);
                let factor = (event.delta_y * 0.0035).exp();
                camera.set(now.zoom_at(at, factor));
            }
        }
    };

    view! {
        <g key="board" w="fill" h="fill" clip fill=CANVAS ref=board.clone()>
            <g
                key="board-input"
                absolute
                w="fill"
                h="fill"
                cursor="grab"
                on:pointer-down=deselect
                on:drag-start=pan_start
                on:drag-step=pan_step
                on:wheel=wheel
            />
            <DotGrid camera=camera />
            <World
                camera=camera
                shapes=shapes
                selected=selected
                move-from=move_from
            />
            <Selection
                camera=camera
                shapes=shapes
                selected=selected
                resizing=resizing
                board=board.clone()
            />
            <AddShape picker=picker hover=hover on-pick={Rc::new(place.clone()) as Rc<dyn Fn(ShapeKind)>} />
            <ZoomBar camera=camera board=board.clone() shapes=shapes selected=selected />
        </g>
    }
}

/// A camera panned by a pointer displacement, in window pixels.
fn panned(from: Camera, delta: Point) -> Camera {
    let zoom = f64::from(from.zoom);
    from.with_origin(WorldPoint::new(
        from.origin.x - f64::from(delta.x) / zoom,
        from.origin.y - f64::from(delta.y) / zoom,
    ))
}
