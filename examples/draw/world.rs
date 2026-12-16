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
use super::shapes::*;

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
    move_from: Signal<Option<(f64, f64)>>,
) -> impl IntoElement {
    view! {
        <plane key="world" absolute left=0.0 top=0.0 w="fill" h="fill" camera=camera>
            for (index, shape) in shapes key={|shape: &Placed| shape.id} {
                <g
                    key="mark"
                    absolute
                    left={shape.x as f32}
                    top={shape.y as f32}
                    w={shape.w as f32}
                    h={shape.h as f32}
                    on:pointer-down={press(index, selected)}
                    on:drag-start={grab(index, shapes, move_from)}
                    on:drag-step={dragged(index, shapes, move_from, camera)}
                >
                    <ShapeMark
                        kind=shape.kind
                        w={shape.w as f32}
                        h={shape.h as f32}
                        tint=SHAPE
                    />
                </g>
            }
        </plane>
    }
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

/// The shape's position when the gesture began, so a step adds a displacement instead of accumulating.
fn grab(
    index: usize,
    shapes: Signal<Vec<Placed>>,
    move_from: Signal<Option<(f64, f64)>>,
) -> impl Fn(&DragInfo) + 'static {
    move |_| {
        move_from.set(shapes.get().get(index).map(|shape| (shape.x, shape.y)));
    }
}

/// A drag step in window pixels, converted through the camera into the shape's world position.
fn dragged(
    index: usize,
    shapes: Signal<Vec<Placed>>,
    move_from: Signal<Option<(f64, f64)>>,
    camera: Signal<Camera>,
) -> impl Fn(&DragInfo) + 'static {
    move |event: &DragInfo| {
        let Some((x0, y0)) = move_from.get() else {
            return;
        };
        let zoom = f64::from(camera.get().zoom);
        let (dx, dy) = (
            f64::from(event.delta.x) / zoom,
            f64::from(event.delta.y) / zoom,
        );
        shapes.update(|list| {
            if let Some(shape) = list.get_mut(index) {
                shape.x = x0 + dx;
                shape.y = y0 + dy;
            }
        });
    }
}
