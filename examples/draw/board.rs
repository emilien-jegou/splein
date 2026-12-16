// Responsibility: The board — the projected world, its grid, the shapes on it, and the input that moves them.

//! The board is the canvas tester, so it is built the way the crate is heading: a `Camera` value, a
//! transform written from it once, and children placed in **world** units inside the group that
//! carries it. Nothing here is a special container yet — that is what `<plane>` will become — so the
//! camera is threaded by hand and the conversions are the demo's own. The shapes of the calls are the
//! ones the spec freezes: a camera operation takes the camera it replaces
//! (`camera.set(c.zoom_at(point, factor))`), so consecutive wheel notches compose.

use std::rc::Rc;

use riode::dsl::{ChildSegment, ElementRef};
use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::controls::*;
use super::picker::*;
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
) -> impl IntoElement {
    let board = use_ref();
    // The card's two indices. They live here rather than in the card because the board's own body
    // runs once, while the card sits in a flow node that is re-evaluated: a handle a rebuilt subtree
    // owns is a handle its rows can outlive. See `Picker`.
    let card_category = use_signal(0usize);
    let card_hover = use_signal(NOTHING);
    let pan_from = use_signal(None::<Camera>);
    let drag_from = use_signal(None::<(f64, f64)>);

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
            shapes.update(|list| {
                list.push(Placed::at(kind, at.x, at.y));
                placed = list.len() - 1;
            });
            selected.set(Some(placed));
            picker.set(false);
        }
    };
    let dismiss = move || picker.set(false);

    let rect = board.clone();
    let down = move |_: &PointerEvent| {
        selected.set(None);
        Propagation::Bubble
    };
    let start = move |_: &DragInfo| pan_from.set(Some(camera.get()));
    let step = move |event: &DragInfo| {
        if let Some(from) = pan_from.get() {
            camera.set(panned(from, event.delta));
        }
    };
    let wheel = move |event: &WheelInfo| {
        let Some(rect) = rect.rect() else {
            return;
        };
        let zoom = camera.get();
        if event.shift {
            camera.set(panned(zoom, Point::new(event.delta_x, event.delta_y)));
        } else {
            let at = Point::new(event.position.x - rect.x, event.position.y - rect.y);
            let factor = (event.delta_y * 0.0035).exp();
            camera.set(zoom.zoom_at(at, factor));
        }
    };

    view! {
        <g key="board" w="fill" h="fill" clip fill=CANVAS ref=board.clone()>
            <g
                key="board-pan"
                absolute
                w="fill"
                h="fill"
                cursor="grab"
                on:pointer-down=down
                on:drag-start=start
                on:drag-step=step
                on:wheel=wheel
            />
            <DotGrid camera=camera board=board.clone() />
            <World camera=camera shapes=shapes selected=selected drag-from=drag_from />
            <SelectionRing camera=camera shapes=shapes selected=selected />
            <ZoomBar camera=camera shapes=shapes board=board.clone() />
            <g absolute right=18.0 bottom=18.0>
                <CornerTools />
            </g>
            if picker.get() {
                <row
                    absolute
                    left=0.0
                    top=38.0
                    w="fill"
                    place="center"
                    hit-test="passthrough"
                    z=40
                >
                    <Picker
                        chosen=card_category
                        hover=card_hover
                        on-pick={Rc::new(place.clone()) as Rc<dyn Fn(ShapeKind)>}
                        on-dismiss={Rc::new(dismiss.clone()) as Rc<dyn Fn()>}
                    />
                </row>
            }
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
