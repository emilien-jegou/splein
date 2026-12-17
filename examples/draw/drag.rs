// Responsibility: A shape drag — what a grab remembers, where the shape follows, and the crawl that
// carries it past the board's edge.

//! # Three moments, and one of them is not a moment
//!
//! A drag is a grab, a step per pointer sample, and a release. The grab remembers the shape's own
//! position and the *world* point the pointer held — not a pair of screen offsets, because while a
//! shape is dragged past the edge the camera crawls, and a screen delta measured against a moving
//! camera would leave the shape behind the finger. Reading the pointer's world position instead puts
//! the shape under the pointer from the live camera, so the crawl carries it correctly by
//! construction.
//!
//! The crawl is the part that is *not* a moment. It is a function of where the pointer is and of how
//! much time has passed, and it is driven by frames rather than by drag events: a pointer held still
//! at the edge of the board sends nothing at all, so an event-driven crawl stops the instant the hand
//! does — the autoscroll a canvas is expected to have is exactly the one that keeps going. Frames keep
//! coming while the crawl writes the camera, because each write dirties the scene and asks for the
//! next frame, and they stop on their own the moment the pointer comes back in.

use std::time::Instant;

use riode::prelude::*;

use super::shapes::Placed;
use super::world::panned;

/// Where a shape was when its drag began, and the world point the pointer held at that moment.
#[derive(Copy, Clone, Debug)]
pub struct Grab {
    /// The shape being moved, by its index in the page's list.
    pub index: usize,
    /// The shape's own position when the grab began, in world units.
    pub from: (f64, f64),
    /// The world point under the pointer when the grab began.
    pub world: WorldPoint,
    /// Where the pointer is now, in window pixels — the crawl's only input between drag events.
    pub pointer: Point,
}

/// Everything a shape move reads and writes, as one argument — the handlers are the moments of one
/// gesture and share all of these.
#[derive(Clone)]
pub struct Moving {
    /// The page's shapes.
    pub shapes: Signal<Vec<Placed>>,
    /// The move in flight.
    pub grab: Signal<Option<Grab>>,
    /// The live projection.
    pub camera: Signal<Camera>,
    /// The board's screen-space box: where the pointer is, and where the edges are.
    ///
    /// Not the plane's own rect. A plane publishes the box it occupies *after* its camera — at 125 %
    /// it reports a 1 500-wide box centred on the board, and at identity the same box as the board —
    /// so it is the projected space, not the viewport. Edge detection and every pointer-to-world
    /// conversion need the frame that does not move.
    pub frame: riode::dsl::ElementRef,
}

/// The band, in screen pixels, at each edge of the board where a drag starts to crawl.
const EDGE_BAND: f32 = 48.0;

/// How fast the camera travels at the deepest point of the band, in screen pixels per second.
///
/// Per second, not per event: a step counted per drag sample would make the speed a function of how
/// often the platform reports the hand — the same gesture twice as fast on a 120 Hz mouse — and it
/// would be nothing at all once the hand stops.
const EDGE_SPEED: f32 = 420.0;

/// The camera displacement a pointer held near the board's edge asks for, in screen pixels per second.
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

/// How long one frame may claim, in seconds.
///
/// A frame that arrives after a stall reports the stall, and a stall is not a crawl: the view would
/// jump by a fifth of a second's worth of travel the instant the window came back. Clamped, the
/// crawl catches up in its own time.
const LONGEST_FRAME: f32 = 0.1;

/// Runs the crawl once per frame, for as long as the layer is mounted.
///
/// Registered from a body that builds once: a post-layout callback outlives no rebuild, and one
/// registered per row would run once per row.
///
/// The elapsed time is the demo's own, measured between frames, and not the frame hook's `dt`. That
/// delta is the *engine's*, and the engine reports zero on any frame where no ticker is running (it
/// discards a banked delta so an idle stretch is not replayed) — which is exactly the frame a crawl
/// that is not an animation gets. A gesture that has to keep moving while the pointer does not needs
/// a clock of its own.
pub fn use_crawl(moving: Moving) {
    let mut previous: Option<Instant> = None;
    use_effect_post_layout(move |_| {
        let now = Instant::now();
        let dt = previous.map_or(0.0, |previous| {
            now.duration_since(previous).as_secs_f32().min(LONGEST_FRAME)
        });
        previous = Some(now);
        crawl(&moving, dt);
    });
}

/// One frame of the crawl: the camera slides toward the pointed-at edge, and the grabbed shape is
/// placed again from the moved camera so it stays under the finger instead of being left behind.
fn crawl(moving: &Moving, dt: f32) {
    let Some(grab) = moving.grab.get() else {
        return;
    };
    let Some(rect) = moving.frame.rect() else {
        return;
    };
    let speed = edge_crawl(grab.pointer, rect);
    if speed == Point::ZERO {
        return;
    }
    let now = panned(moving.camera.get(), Point::new(speed.x * dt, speed.y * dt));
    moving.camera.set(now);
    place(moving, grab, &now, grab.pointer);
}

/// Puts the grabbed shape where the pointer holds it, read through `camera`.
fn place(moving: &Moving, grab: Grab, camera: &Camera, pointer: Point) {
    let Some(world) = pointer_world(camera, &moving.frame, pointer) else {
        return;
    };
    let (x, y) = (
        grab.from.0 + (world.x - grab.world.x),
        grab.from.1 + (world.y - grab.world.y),
    );
    moving.shapes.update(|list| {
        if let Some(shape) = list.get_mut(grab.index) {
            shape.x = x;
            shape.y = y;
        }
    });
}

/// Turns a screen point into the world point the pointer is over.
fn pointer_world(camera: &Camera, frame: &riode::dsl::ElementRef, at: Point) -> Option<WorldPoint> {
    let rect = frame.rect()?;
    Some(camera.to_world(Point::new(at.x - rect.x, at.y - rect.y)))
}

/// Starts a move: the shape's own position, and the world point the pointer held.
///
/// The point is the *press*, not the sample that reported the drag: a drag begins when the pointer has
/// already travelled the slop the router needs to tell a drag from a click, and `drag-start` reports
/// where the pointer is at that moment. Taking that as the grab point would spend the slop on nothing
/// and leave the shape behind the finger by exactly that much — 4 points of travel lost per gesture,
/// and the first four of a slow drag swallowed whole.
pub fn grab_at(index: usize, moving: Moving) -> impl Fn(&DragInfo) + 'static {
    move |event: &DragInfo| {
        let Some(shape) = moving.shapes.get().get(index).map(|shape| (shape.x, shape.y)) else {
            return;
        };
        let now = moving.camera.get();
        let press = Point::new(
            event.position.x - event.delta.x,
            event.position.y - event.delta.y,
        );
        let Some(world) = pointer_world(&now, &moving.frame, press) else {
            return;
        };
        moving.grab.set(Some(Grab {
            index,
            from: shape,
            world,
            pointer: press,
        }));
    }
}

/// One step of a move: the pointer's new position is remembered (the crawl reads it between events)
/// and the shape follows it.
///
/// The crawl is deliberately not here: it is the frame hook's, so a step cannot be counted twice, and
/// so it keeps running when this is never called again.
pub fn drag_step(moving: Moving) -> impl Fn(&DragInfo) + 'static {
    move |event: &DragInfo| {
        let Some(grab) = moving.grab.get() else {
            return;
        };
        let grab = Grab {
            pointer: event.position,
            ..grab
        };
        moving.grab.set(Some(grab));
        let now = moving.camera.get();
        place(&moving, grab, &now, event.position);
    }
}

/// Ends a move, so the next step before another grab does nothing.
pub fn drag_end(moving: Moving) -> impl Fn(&DragInfo) + 'static {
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
    fn the_crawl_is_a_speed_and_grows_after_a_second() {
        // The whole reason it is per second: the same pointer after one second of frames has to have
        // travelled the stated speed, whatever the frame rate hands the hook.
        let speed = edge_crawl(Point::new(0.0, 300.0), board());
        let one_second: f32 = (0..120).map(|_| speed.x * (1.0 / 120.0)).sum();
        assert!(
            (one_second - EDGE_SPEED).abs() < 0.5,
            "a second of a pinned pointer travelled {one_second}, not {EDGE_SPEED}"
        );
    }

    #[test]
    fn the_crawl_moves_the_view_toward_the_pointer_not_away_from_it() {
        // The direction that reads wrong: `panned` takes the *content's* delta, so the pointer at the
        // right edge must make the origin move further right — the view travelling out, not the paper
        // sliding under a still hand.
        let crawl = edge_crawl(Point::new(798.0, 300.0), board());
        let camera = panned(Camera::IDENTITY, crawl);
        assert!(camera.origin.x > 0.0, "origin {:?}", camera.origin);

        let crawl = edge_crawl(Point::new(2.0, 300.0), board());
        let camera = panned(Camera::IDENTITY, crawl);
        assert!(camera.origin.x < 0.0, "origin {:?}", camera.origin);
    }
}
