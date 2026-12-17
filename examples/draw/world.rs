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
        let plane = plane.clone();
        let zoom = zoom.clone();
        move |event: &WheelInfo| {
            let Some(rect) = plane.rect() else {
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
        let plane = plane.clone();
        let zoom = zoom.clone();
        let pinch_scale = use_signal(1.0f32);
        move |event: &PinchInfo| {
            let Some(rect) = plane.rect() else {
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
        plane: plane.clone(),
    };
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
                    on:drag-start={held(index, moving.clone())}
                    on:drag-step={dragged(moving.clone())}
                    on:drag-end={dropped(moving.clone())}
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
fn panned(from: Camera, delta: Point) -> Camera {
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

/// Where a shape was when its drag began, and the world point the pointer held at that moment.
///
/// The world point is the whole reason this is not a pair of screen offsets: while a shape is dragged
/// past the edge the camera crawls, and a screen delta measured against a moving camera would leave
/// the shape behind the finger. Reading the pointer's *world* position instead means the shape is
/// placed under the pointer from the live camera, so the crawl carries it correctly by construction.
#[derive(Copy, Clone, Debug)]
pub struct Grab {
    /// The shape being moved, by its index in the page's list.
    pub index: usize,
    /// The shape's own position when the grab began, in world units.
    pub from: (f64, f64),
    /// The world point under the pointer when the grab began.
    pub world: WorldPoint,
}

/// The band, in screen pixels, at each edge of the board where a drag starts to crawl.
const EDGE_BAND: f32 = 48.0;

/// How far the camera moves per drag event at the deepest point of the band, in screen pixels.
///
/// Saturating, so the crawl accelerates as the pointer goes further out and stops the instant it comes
/// back in — the policy the scroller's own autoscroll uses, in the only units a camera has.
const EDGE_SPEED: f32 = 7.0;

/// The camera displacement a pointer held near the board's edge asks for, in screen pixels.
///
/// Signed as [`panned`] reads it, which is the part that is easy to get backwards: a delta is the
/// *content's* motion, so the pointer at the leading edge asks for content to move right (positive)
/// and at the trailing edge for it to move left (negative) — the view travelling toward the edge, not
/// the paper sliding under a stationary hand.
///
/// Zero anywhere in the middle, which is what makes it a filter rather than a mode: there is nothing
/// to switch off when the pointer leaves.
pub fn edge_crawl(pointer: Point, rect: ResolvedRect) -> Point {
    fn axis(value: f32, start: f32, extent: f32) -> f32 {
        let leading = value - start;
        let trailing = start + extent - value;
        if leading < EDGE_BAND {
            (1.0 - (leading / EDGE_BAND).clamp(0.0, 1.0)) * EDGE_SPEED
        } else if trailing < EDGE_BAND {
            -(1.0 - (trailing / EDGE_BAND).clamp(0.0, 1.0)) * EDGE_SPEED
        } else {
            0.0
        }
    }
    Point::new(
        axis(pointer.x, rect.x, rect.width),
        axis(pointer.y, rect.y, rect.height),
    )
}

/// Turns the grab into the world point the pointer is over, so the shape can be placed from it.
fn pointer_world(camera: &Camera, plane: &riode::dsl::ElementRef, at: Point) -> Option<WorldPoint> {
    let rect = plane.rect()?;
    Some(camera.to_world(Point::new(at.x - rect.x, at.y - rect.y)))
}

/// Everything a shape move reads and writes, as one argument — the handlers are three moments of one
/// gesture and share all four of these.
#[derive(Clone)]
pub struct Moving {
    /// The page's shapes.
    pub shapes: Signal<Vec<Placed>>,
    /// The move in flight.
    pub grab: Signal<Option<Grab>>,
    /// The live projection.
    pub camera: Signal<Camera>,
    /// The plane, for the pointer's own frame and the board's edges.
    pub plane: riode::dsl::ElementRef,
}

/// Starts a move: the shape's own position, and the world point the pointer held.
///
/// The point is the *press*, not the sample that reported the drag: a drag begins when the pointer has
/// already travelled the slop the router needs to tell a drag from a click, and `drag-start` reports
/// where the pointer is at that moment. Taking that as the grab point would spend the slop on nothing
/// and leave the shape behind the finger by exactly that much — 4 points of travel lost per gesture,
/// and the first four of a slow drag swallowed whole.
fn held(index: usize, moving: Moving) -> impl Fn(&DragInfo) + 'static {
    move |event: &DragInfo| {
        let Some(shape) = moving.shapes.get().get(index).map(|shape| (shape.x, shape.y)) else {
            return;
        };
        let now = moving.camera.get();
        let press = Point::new(
            event.position.x - event.delta.x,
            event.position.y - event.delta.y,
        );
        let Some(world) = pointer_world(&now, &moving.plane, press) else {
            return;
        };
        moving.grab.set(Some(Grab {
            index,
            from: shape,
            world,
        }));
    }
}

/// One step of a move: the shape follows the pointer, and the camera crawls if the pointer is at the
/// board's edge — after which the shape is placed again, from the moved camera, so it stays under the
/// finger instead of being left behind by the crawl.
fn dragged(moving: Moving) -> impl Fn(&DragInfo) + 'static {
    move |event: &DragInfo| {
        let Some(held) = moving.grab.get() else {
            return;
        };
        let mut now = moving.camera.get();
        if let Some(rect) = moving.plane.rect() {
            let crawl = edge_crawl(event.position, rect);
            if crawl.x != 0.0 || crawl.y != 0.0 {
                now = panned(now, crawl);
                moving.camera.set(now);
            }
        }
        let Some(world) = pointer_world(&now, &moving.plane, event.position) else {
            return;
        };
        let (x, y) = (
            held.from.0 + (world.x - held.world.x),
            held.from.1 + (world.y - held.world.y),
        );
        moving.shapes.update(|list| {
            if let Some(shape) = list.get_mut(held.index) {
                shape.x = x;
                shape.y = y;
            }
        });
    }
}

/// Ends a move, so the next step before another grab does nothing.
fn dropped(moving: Moving) -> impl Fn(&DragInfo) + 'static {
    move |_| moving.grab.set(None)
}

#[cfg(test)]
mod crawl_tests {
    use super::*;

    fn board() -> ResolvedRect {
        ResolvedRect::builder().x(0.0).y(0.0).width(800.0).height(600.0).build()
    }

    #[test]
    fn the_crawl_is_zero_away_from_every_edge() {
        assert_eq!(edge_crawl(Point::new(400.0, 300.0), board()), Point::ZERO);
    }

    #[test]
    fn the_crawl_points_at_the_edge_the_pointer_is_in() {
        let left = edge_crawl(Point::new(2.0, 300.0), board());
        let right = edge_crawl(Point::new(798.0, 300.0), board());
        let top = edge_crawl(Point::new(400.0, 2.0), board());
        let bottom = edge_crawl(Point::new(400.0, 598.0), board());
        assert!(left.x > 0.0 && left.y == 0.0, "{left:?}");
        assert!(right.x < 0.0 && right.y == 0.0, "{right:?}");
        assert!(top.y > 0.0 && top.x == 0.0, "{top:?}");
        assert!(bottom.y < 0.0 && bottom.x == 0.0, "{bottom:?}");
    }

    #[test]
    fn the_crawl_moves_the_view_toward_the_pointer_not_away_from_it() {
        // The direction that reads wrong: `panned` takes the *content's* delta, so the pointer at the
        // right edge must make the origin move further right — the view travelling out, not the paper
        // sliding under a still hand.
        let mut camera = Camera::IDENTITY;
        let crawl = edge_crawl(Point::new(798.0, 300.0), board());
        camera = panned(camera, crawl);
        assert!(camera.origin.x > 0.0, "origin {:?}", camera.origin);

        let crawl = edge_crawl(Point::new(2.0, 300.0), board());
        camera = panned(Camera::IDENTITY, crawl);
        assert!(camera.origin.x < 0.0, "origin {:?}", camera.origin);
    }
}
