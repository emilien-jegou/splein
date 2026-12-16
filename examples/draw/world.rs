// Responsibility: The board's three layers — the world transform, the dot grid, the selection with
// its resize handles.

//! Nothing here owns state. A layer is a child segment whose closure reads the camera and the shapes
//! when it paints, which is why panning redraws the grid without asking anyone: the segment *is* the
//! subscription. The day `<plane>` lands, this file is what the plane absorbs — a world transform, a
//! viewport-space grid and a screen-space selection are exactly the three things a projected subtree
//! has to compose.

use std::rc::Rc;

use riode::dsl::{ChildSegment, ElementRef};
use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::edit::{Corner, Resize};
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

/// The dot grid: one dot per world grid point inside the viewport.
///
/// Derived, not stored — a segment recomputes it when the camera or the board's size changes. The
/// pitch doubles as the camera pulls back so the count stays bounded at any zoom, which is the one
/// place the demo has to be careful: this is exactly the per-node cost `WorldWindow` exists to avoid
/// for content, and a grid does not get to be the 4 000-node exception.
#[component]
pub fn DotGrid(camera: Signal<Camera>, board: ElementRef) -> impl IntoElement {
    let segment = ChildSegment::Dynamic(Rc::new(move || {
        let Some(rect) = board.rect() else {
            return Vec::new();
        };
        let at = camera.get();
        let mut pitch = f64::from(GRID) * f64::from(at.zoom);
        let mut step = f64::from(GRID);
        while pitch < 22.0 {
            pitch *= 2.0;
            step *= 2.0;
        }
        let low = at.to_world(Point::new(0.0, 0.0));
        let high = at.to_world(Point::new(rect.width, rect.height));
        let mut dots = Vec::new();
        let mut y = (low.y / step).floor() * step;
        while y <= high.y {
            let mut x = (low.x / step).floor() * step;
            while x <= high.x {
                let p = at.to_viewport(WorldPoint::new(x, y));
                dots.push(
                    view! {
                        <g absolute left=p.x top=p.y w=1.7 h=1.7 rounded=999.0 fill=DOT />
                    }
                    .into_element(),
                );
                x += step;
            }
            y += step;
        }
        dots
    }));
    view! { <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough" /> }
        .child_segments(vec![segment])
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
    let size = use_window_size();
    let segment = ChildSegment::Dynamic(Rc::new(move || {
        shapes
            .get()
            .iter()
            .enumerate()
            .map(|(index, shape)| {
                let (x, y, w, h) = (
                    shape.x as f32,
                    shape.y as f32,
                    shape.w as f32,
                    shape.h as f32,
                );
                let pick = move |_: &PointerEvent| {
                    selected.set(Some(index));
                    Propagation::Stop
                };
                let grab = move |_: &DragInfo| {
                    let list = shapes.get();
                    move_from.set(list.get(index).map(|s| (s.x, s.y)));
                };
                let move_it = move |event: &DragInfo| {
                    let Some((x0, y0)) = move_from.get() else {
                        return;
                    };
                    let zoom = f64::from(camera.get().zoom);
                    let dx = f64::from(event.delta.x) / zoom;
                    let dy = f64::from(event.delta.y) / zoom;
                    shapes.update(|list| {
                        if let Some(shape) = list.get_mut(index) {
                            shape.x = x0 + dx;
                            shape.y = y0 + dy;
                        }
                    });
                };
                view! {
                    <g
                        key=format!("shape-{index}")
                        absolute
                        left=x
                        top=y
                        w=w
                        h=h
                        on:pointer-down=pick
                        on:drag-start=grab
                        on:drag-step=move_it
                    >
                        <ShapeMark kind=shape.kind w=w h=h tint=SHAPE />
                    </g>
                }
                .into_element()
            })
            .collect()
    }));
    view! {
        <g
            key="world"
            absolute
            left=0.0
            top=0.0
            w="fill"
            h="fill"
            transform={use_memo(move || {
                let view = size.get();
                projection(camera.get(), (view.w, view.h))
            })}
        />
    }
    .child_segments(vec![segment])
}

/// The selected shape's ring and its four resize handles, drawn in screen space so they stay one and
/// a half pixels at any zoom.
///
/// A handle is 8 points whatever the camera says, which is the whole reason this layer is not inside
/// the world: a handle scaled by the projection would be unclickable at 10 % and a slab at 800 %. The
/// box it describes is still world space, so the drag converts the pointer back through the camera.
#[component]
pub fn Selection(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    resizing: Signal<Option<Resize>>,
    board: ElementRef,
) -> impl IntoElement {
    let segment = ChildSegment::Dynamic(Rc::new(move || {
        let Some(index) = selected.get() else {
            return Vec::new();
        };
        let Some(shape) = shapes.get().get(index).cloned() else {
            return Vec::new();
        };
        let at = camera.get();
        let corner = at.to_viewport(WorldPoint::new(shape.x, shape.y));
        let far = at.to_viewport(WorldPoint::new(shape.x + shape.w, shape.y + shape.h));
        let (w, h) = (far.x - corner.x, far.y - corner.y);
        let mut out = vec![view! {
            <g
                key="selection-ring"
                absolute
                left=corner.x
                top=corner.y
                w=w
                h=h
                stroke=(1.5, SELECT)
                hit-test="passthrough"
            />
        }
        .into_element()];
        for (order, spot) in Corner::ALL.into_iter().enumerate() {
            let p = at.to_viewport(spot.at(&shape));
            // The anchor is read *now*, at build, and copied into the handler: a `Resize` holding a
            // corner name would re-read the opposite corner of a box that has already moved under
            // the pointer, and the anchor would drift with the edge it is meant to hold.
            let anchor = spot.opposite().at(&shape);
            let grab = move |_: &DragInfo| {
                resizing.set(Some(Resize { index, anchor }));
            };
            let resize = {
                let board = board.clone();
                move |event: &DragInfo| {
                    let Some(job) = resizing.get() else {
                        return;
                    };
                    let Some(rect) = board.rect() else {
                        return;
                    };
                    let local = Point::new(event.position.x - rect.x, event.position.y - rect.y);
                    let pointer = camera.get().to_world(local);
                    let (x, y, w, h) = super::edit::boxed(job.anchor, pointer);
                    shapes.update(|list| {
                        if let Some(moved) = list.get_mut(job.index) {
                            moved.x = x;
                            moved.y = y;
                            moved.w = w;
                            moved.h = h;
                        }
                    });
                }
            };
            out.push(
                view! {
                    <g
                        key=format!("handle-{order}")
                        absolute
                        left={p.x - 4.0}
                        top={p.y - 4.0}
                        w=8.0
                        h=8.0
                        rounded=1.5
                        fill=Color::white_alpha(1.0)
                        stroke=(1.5, SELECT)
                        cursor="resize_nwse"
                        role="button"
                        label="Resize"
                        on:drag-start=grab
                        on:drag-step=resize
                    />
                }
                .into_element(),
            );
        }
        out
    }));
    view! { <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough" /> }
        .child_segments(vec![segment])
}
