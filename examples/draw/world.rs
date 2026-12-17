// Responsibility: The board's three layers — the world transform, the dot grid, the selection with
// its resize handles.

//! Nothing here owns the document. The camera and the shapes are the page's signals, and every layer
//! derives what it draws from them: a `use_memo` over the signals a layer reads *is* its subscription,
//! so panning redraws the grid and moving a shape redraws that shape, without either layer asking
//! anyone. The plane absorbs the first of the three things this file composes — a projected subtree,
//! a viewport-space grid and a screen-space selection; the other two are still derived here, from the
//! camera, because no view publishes a plane's projection yet.
//!
//! Lists are the DSL's keyed `for`, never a hand-assembled `ChildSegment`: the loop keys each row by
//! its own identity, so adding a shape builds one row and leaves the others' nodes, layout and hook
//! scopes alone.

use riode::prelude::*;

use super::chrome::*;
use super::drag::*;
use super::shapes::*;
use super::zoom::*;

/// The plane: every shape, placed in world units, projected through the page's camera.
///
/// A shape answers two gestures and nothing else — a press selects it, a drag moves it. Resizing is
/// the handles' business (`Selection`), because a handle is a screen-space target and a shape is not.
///
/// The projection is the engine's now: `<plane camera=camera>` states *what* space the children are
/// in, and the matrix is resolved where the box is known. The demo used to derive it in a memo —
/// `(p − origin)·zoom`, corrected for the centre the engine scales about — which is work no app should
/// have to redo, and the thing to look at when a canvas drifts as it zooms.
#[component]
pub fn World(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    grab: Signal<Option<Grab>>,
    zoom: Zoom,
    board: riode::dsl::ElementRef,
) -> impl IntoElement {
    // The camera the gesture started from, and the plane's own box. The gestures live *here*, on the
    // plane, and not on a background box under the board: a hit chain is a path to the root, so a
    // full-bleed sibling painted below the plane is never offered a press at all. On the plane, a
    // press on a shape reaches the shape (it is deeper and claims the press itself) and a press on
    // nothing reaches the plane — which is the whole definition of a canvas background.
    let pan_from = use_signal(None::<Camera>);
    let plane: riode::dsl::ElementRef = use_ref();
    let pan_start = move |_: &DragInfo| pan_from.set(Some(camera.get()));
    let pan_step = move |event: &DragInfo| {
        if let Some(from) = pan_from.get() {
            camera.set(panned(from, event.delta));
        }
    };
    let pan_end = move |_: &DragInfo| pan_from.set(None);
    // `Stop`, not `Bubble`: a drag is delivered over the press chain of a press something *claimed*,
    // so a canvas that lets its press through never receives `drag-start` — which is why the board
    // could not be panned while every box still looked right. Claiming it is also the truth of the
    // gesture: nothing under a canvas wants its press.
    let deselect = move |_: &PointerEvent| {
        selected.set(None);
        Propagation::Stop
    };
    // A wheel is two devices wearing one event. A touch surface reports the fingers' own distance
    // (`precise`) and means *scroll* — two fingers side by side pan, which is the gesture the
    // platform already taught the hand. A notched wheel, and a touchpad pinch (which arrives as
    // ctrl+scroll), mean *zoom*, and both keep the pointer's own point still.
    let wheel = {
        let board = board.clone();
        let zoom = zoom.clone();
        move |event: &WheelInfo| {
            let Some(rect) = board.rect() else {
                return;
            };
            let pans = event.shift || (event.precise && !event.ctrl);
            if pans {
                let now = camera.get();
                camera.set(panned(now, Point::new(event.delta_x, event.delta_y)));
            } else {
                let at = Point::new(event.position.x - rect.x, event.position.y - rect.y);
                zoom.by((event.delta_y * 0.0035).exp(), at);
            }
        }
    };
    // A pinch is a zoom *and* a drag: the contacts spread (scale) while their midpoint travels
    // (delta). Both are honoured, and the scale is anchored at the midpoint because that is the point
    // the fingers are holding.
    let pinch = {
        let board = board.clone();
        let zoom = zoom.clone();
        let pinch_scale = use_signal(1.0f32);
        move |event: &PinchInfo| {
            let Some(rect) = board.rect() else {
                return;
            };
            if event.phase == GesturePhase::Started || event.phase == GesturePhase::Cancelled {
                pinch_scale.set(1.0);
                return;
            }
            let at = Point::new(event.position.x - rect.x, event.position.y - rect.y);
            let last = pinch_scale.get();
            if event.scale > 0.0 && last > 0.0 {
                zoom.by(event.scale / last, at);
                pinch_scale.set(event.scale);
            }
            camera.set(panned(camera.get(), event.delta));
        }
    };
    let moving = Moving {
        shapes,
        grab,
        camera,
        frame: board.clone(),
    };
    // The crawl runs on frames, not on the drag's own samples: a hand parked at the board's edge
    // sends nothing at all, and this is the one gesture that must not stop when the hand does.
    use_crawl(moving.clone());
    view! {
        <plane
            key="world"
            absolute
            left=0.0
            top=0.0
            w="fill"
            h="fill"
            camera=camera
            ref=plane.clone()
            on:pointer-down=deselect
            on:drag-start=pan_start
            on:drag-step=pan_step
            on:drag-end=pan_end
            on:wheel=wheel
            on:pinch=pinch
        >
            for (index, shape) in shapes key={|shape: &Placed| shape.id} {
                <node
                    key="mark"
                    x={shape.x}
                    y={shape.y}
                    w={shape.w}
                    h={shape.h}
                    on:pointer-down={press(index, selected)}
                    on:drag-start={grab_at(index, moving.clone())}
                    on:drag-step={drag_step(moving.clone())}
                    on:drag-end={drag_end(moving.clone())}
                >
                    <ShapeMark
                        kind=shape.kind
                        w={shape.w as f32}
                        h={shape.h as f32}
                        tint=SHAPE
                    />
                </node>
            }
        </plane>
    }
}

/// A camera panned by a pointer displacement, in window pixels.
///
/// `delta` is the gesture's displacement from where it started, so this is computed from the camera
/// the drag began with — the same shape the shapes' own drag uses, and for the same reason: a step
/// that accumulated onto the live camera would drift by its own rounding.
pub(super) fn panned(from: Camera, delta: Point) -> Camera {
    let zoom = f64::from(from.zoom);
    from.with_origin(WorldPoint::new(
        from.origin.x - f64::from(delta.x) / zoom,
        from.origin.y - f64::from(delta.y) / zoom,
    ))
}

/// A press on a shape selects it, and stops there: the board behind it would otherwise clear it.
fn press(
    index: usize,
    selected: Signal<Option<usize>>,
) -> impl Fn(&PointerEvent) -> Propagation + 'static {
    move |_| {
        selected.set(Some(index));
        Propagation::Stop
    }
}
