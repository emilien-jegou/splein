// Responsibility: The selection — the ring and the four resize handles over the selected shape.

//! Drawn in **screen** space, because a handle is a target: 8 points whatever the camera says. A
//! handle scaled by the projection would be unclickable at 10 % and a slab at 800 %. The box it
//! describes is still world space, so a drag converts the pointer back through the camera.

use riode::dsl::ElementRef;
use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::edit::{Corner, Resize};
use super::shapes::Placed;

/// What the selection draws: the selected shape, and the box it covers on screen.
///
/// Derived once per change rather than per handle, so the four handles and the ring cannot disagree
/// about which box they are drawing.
#[derive(Clone, Debug)]
pub struct Marquee {
    index: usize,
    shape: Placed,
    at: Camera,
}

impl Marquee {
    /// The box on screen: left, top, width, height, in viewport coordinates.
    fn ring(&self) -> (f32, f32, f32, f32) {
        let corner = self
            .at
            .to_viewport(WorldPoint::new(self.shape.x, self.shape.y));
        let far = self.at.to_viewport(WorldPoint::new(
            self.shape.x + self.shape.w,
            self.shape.y + self.shape.h,
        ));
        (corner.x, corner.y, far.x - corner.x, far.y - corner.y)
    }

    /// One handle's top-left corner, centred on the world corner it drags.
    fn handle(&self, corner: Corner) -> (f32, f32) {
        let p = self.at.to_viewport(corner.at(&self.shape));
        (p.x - 4.0, p.y - 4.0)
    }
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
    let target = use_memo(move || {
        let index = selected.get()?;
        let shape = shapes.get().get(index).cloned()?;
        Some(Marquee {
            index,
            shape,
            at: camera.get(),
        })
    });
    view! {
        <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough">
            if let Some(marquee) = target.get() {
                <g
                    key="selection-ring"
                    absolute
                    left={marquee.ring().0}
                    top={marquee.ring().1}
                    w={marquee.ring().2}
                    h={marquee.ring().3}
                    stroke=(1.5, SELECT)
                    hit-test="passthrough"
                />
                <Handles
                    marquee=marquee
                    resizing=resizing
                    board=board.clone()
                    camera=camera
                    shapes=shapes
                />
            }
        </g>
    }
}

/// The four handles, as their own component.
///
/// A component rather than a loop in [`Selection`]'s own view because a `for` row is a closure the
/// list may re-run: anything it captures it has to own, and an `ElementRef` cannot be moved out of the
/// body it was passed in. Here the clone happens in a plain function body, where it can.
#[component]
fn Handles(
    marquee: Marquee,
    resizing: Signal<Option<Resize>>,
    board: ElementRef,
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
) -> impl IntoElement {
    let board = board.clone();
    view! {
        <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough">
        for (order, corner) in Corner::ALL key=_ {
            <g
                key={format!("handle-{order}")}
                absolute
                left={marquee.handle(corner).0}
                top={marquee.handle(corner).1}
                w=8.0
                h=8.0
                rounded=1.5
                fill=Color::white_alpha(1.0)
                stroke=(1.5, SELECT)
                cursor="resize_nwse"
                role="button"
                label="Resize"
                on:drag-start={held(marquee.index, corner, &marquee.shape, resizing)}
                on:drag-step={resized(resizing, board.clone(), camera, shapes)}
            />
        }
        </g>
    }
}

/// The anchor is read *now*, at build, and copied into the handler: a `Resize` holding a corner name
/// would re-read the opposite corner of a box that has already moved under the pointer, and the
/// anchor would drift with the edge it is meant to hold.
fn held(
    index: usize,
    corner: Corner,
    shape: &Placed,
    resizing: Signal<Option<Resize>>,
) -> impl Fn(&DragInfo) + 'static {
    let anchor = corner.opposite().at(shape);
    move |_| resizing.set(Some(Resize { index, anchor }))
}

/// A resize step: the pointer is projected back into the world, and the box spans it and the anchor.
fn resized(
    resizing: Signal<Option<Resize>>,
    board: ElementRef,
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
) -> impl Fn(&DragInfo) + 'static {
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
}
