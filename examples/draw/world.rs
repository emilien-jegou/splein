// Responsibility: The projected layers of the board — the world transform, the dot grid and the
// selection ring, each derived from the camera rather than stored.

//! Nothing here owns state. A layer is a child segment whose closure reads the camera and the shapes
//! when it paints, which is why panning redraws the grid without asking anyone: the segment is the
//! subscription. The day `<plane>` lands, this file is what the plane absorbs — a world transform, a
//! viewport-space grid and a screen-space ring are exactly the three things a projected subtree has
//! to compose.

use std::rc::Rc;

use riode::dsl::{ChildSegment, ElementRef};
use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::shapes::*;

/// The world → viewport projection, as the transform the world group carries.
///
/// The multiply runs in `f64` and the cast comes last: that ordering is the rebase, and it is why a
/// shape a hundred million units out would still land on the right pixel.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a viewport coordinate is a pixel; the world magnitude was multiplied in f64 first"
)]
pub fn projection(camera: Camera) -> Transform {
    let zoom = f64::from(camera.zoom);
    Transform {
        a: camera.zoom,
        b: 0.0,
        c: 0.0,
        d: camera.zoom,
        tx: (-camera.origin.x * zoom) as f32,
        ty: (-camera.origin.y * zoom) as f32,
    }
}

/// The dot grid: one dot per world grid point inside the viewport.
///
/// Derived, not stored — a segment recomputes it when the camera or the board's size changes. The
/// pitch doubles as the camera pulls back so the count stays bounded at any zoom, which is the one
/// place the demo has to be careful: this is exactly the per-node cost `WorldWindow` exists to avoid
/// for content, and a grid does not get to be the 4 000-node exception.
#[component]
fn DotGrid(camera: Signal<Camera>, board: ElementRef) -> impl IntoElement {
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
    view! { <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="none" />
    }
    .child_segments(vec![segment])
}

/// The world group: one transform, and every shape placed in world units inside it.
#[component]
fn World(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    drag_from: Signal<Option<(f64, f64)>>,
) -> impl IntoElement {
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
                    drag_from.set(list.get(index).map(|s| (s.x, s.y)));
                };
                let move_it = move |event: &DragInfo| {
                    let Some((x0, y0)) = drag_from.get() else {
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
        absolute
        left=0.0
        top=0.0
        w="fill"
        h="fill"
        transform={use_memo(move || projection(camera.get()))}
    />
    }
    .child_segments(vec![segment])
}

/// The selected shape's ring, drawn in screen space so it stays one and a half pixels at any zoom.
#[component]
fn SelectionRing(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
) -> impl IntoElement {
    let segment = ChildSegment::Dynamic(Rc::new(move || {
        let Some(index) = selected.get() else {
            return Vec::new();
        };
        let list = shapes.get();
        let Some(shape) = list.get(index) else {
            return Vec::new();
        };
        let at = camera.get();
        let corner = at.to_viewport(WorldPoint::new(shape.x, shape.y));
        let far = at.to_viewport(WorldPoint::new(shape.x + shape.w, shape.y + shape.h));
        let (w, h) = (far.x - corner.x, far.y - corner.y);
        let handle = |x: f32, y: f32| -> Element {
            view! {
                <g
                    absolute
                    left=x
                    top=y
                    w=7.0
                    h=7.0
                    rounded=1.5
                    fill=Color::white_alpha(1.0)
                    stroke=(1.0, SELECT)
                />
            }
            .into_element()
        };
        vec![
            view! {
                <g
                    absolute
                    left=corner.x
                    top=corner.y
                    w=w
                    h=h
                    stroke=(1.5, SELECT)
                />
            }
            .into_element(),
            handle(corner.x - 3.5, corner.y - 3.5),
            handle(corner.x + w - 3.5, corner.y - 3.5),
            handle(corner.x - 3.5, corner.y + h - 3.5),
            handle(corner.x + w - 3.5, corner.y + h - 3.5),
        ]
    }));
    view! { <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="none" />
    }
    .child_segments(vec![segment])
}
