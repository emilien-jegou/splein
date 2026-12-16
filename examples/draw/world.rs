// Responsibility: The board's three layers — the world transform, the dot grid, the selection with
// its resize handles.

//! Nothing here owns the document. The camera and the shapes are the page's signals, and every layer
//! derives what it draws from them: a `use_memo` over the signals a layer reads *is* its subscription,
//! so panning redraws the grid and moving a shape redraws that shape, without either layer asking
//! anyone. The day `<plane>` lands, this file is what it absorbs — a projected subtree, a
//! viewport-space grid and a screen-space selection are the three things a plane has to compose.
//!
//! Lists are the DSL's keyed `for`, never a hand-assembled `ChildSegment`: the loop keys each row by
//! its own identity, so adding a shape builds one row and leaves the others' nodes, layout and hook
//! scopes alone.

use riode::prelude::*;

use super::chrome::*;
use super::shapes::*;

/// The world → viewport projection, as the transform the world group carries.
///
/// Wanted: world `p` on viewport pixel `(p − origin) · zoom`. Written over `size`, because the engine
/// applies a node's linear transform about its **box centre** (`LayoutNode::effective_transform`):
/// a `scale` on a `w × h` carrier is `T(c)·S·T(−c)` with `c = (w/2, h/2)`, so a matrix that is the
/// plain projection lands everything `c·(1 − zoom)` off, drifting further the more you zoom and
/// invisible at 100 %. The translate below cancels it, which is the whole correction:
/// `tx = (zoom − 1)·w/2 − origin.x·zoom`.
///
/// The multiply runs in `f64` and the cast comes last: that ordering is the rebase, and it is why a
/// shape a hundred million units out would still land on the right pixel.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a viewport coordinate is a pixel; the world magnitude was multiplied in f64 first"
)]
pub fn projection(camera: Camera, size: (f32, f32)) -> Transform {
    let zoom = f64::from(camera.zoom);
    let half_w = f64::from(size.0) * 0.5;
    let half_h = f64::from(size.1) * 0.5;
    Transform {
        a: camera.zoom,
        b: 0.0,
        c: 0.0,
        d: camera.zoom,
        tx: ((zoom - 1.0) * half_w - camera.origin.x * zoom) as f32,
        ty: ((zoom - 1.0) * half_h - camera.origin.y * zoom) as f32,
    }
}

/// The world group: one transform, and every shape placed in world units inside it.
///
/// A shape answers two gestures and nothing else — a press selects it, a drag moves it. Resizing is
/// the handles' business (`Selection`), because a handle is a screen-space target and a shape is not.
#[component]
pub fn World(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    move_from: Signal<Option<(f64, f64)>>,
) -> impl IntoElement {
    // The carrier's own box, which the projection has to know about: the transform is applied about
    // its centre, and the board fills the window. Read inside the memo, so a resize re-derives the
    // matrix on the paint drain instead of rebuilding this component.
    let view = use_window_size();
    let transform = use_memo(move || {
        let view = view.get();
        projection(camera.get(), (view.w, view.h))
    });
    view! {
        <g key="world" absolute left=0.0 top=0.0 w="fill" h="fill" transform=transform>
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
        </g>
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
