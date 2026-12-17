// Responsibility: The board's two floating controls — the zoom bar and the button that opens the
// shape picker.

use std::rc::Rc;

use riode::dsl::ElementRef;
use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::icons::Icon;
use super::picker::*;
use super::shapes::{Placed, ShapeKind};
use super::zoom::*;

/// The camera that puts the world origin in the middle of `rect` at 100 %.
///
/// "Centre the view" cannot mean `Camera::IDENTITY`: an origin-based camera with a zero origin puts
/// the world origin in the board's *top-left corner*, so resetting to it would leave the document
/// hanging off the edge. The centre is the point the user means, and it is arithmetic on the box.
pub fn centred(rect: ResolvedRect) -> Camera {
    Camera::IDENTITY.with_origin(WorldPoint::new(
        -f64::from(rect.width) * 0.5,
        -f64::from(rect.height) * 0.5,
    ))
}

/// The zoom bar: the two steps, the percentage, and the two resets.
///
/// Every button writes the camera through a pure operation on the camera it read, anchored at the
/// viewport's centre — the same shape a wheel notch uses, which is why a double-clicked `+` composes
/// instead of each press recomputing from a stale projection. `Clear` is the only one that touches
/// the document, and it resets the view as well: a board that is empty and still zoomed to 40 000 %
/// somewhere off the origin is not the state anybody asked for.
#[component]
pub fn ZoomBar(
    camera: Signal<Camera>,
    board: ElementRef,
    shapes: Signal<Vec<Placed>>,
    selected: Signal<Option<usize>>,
    zoom: Zoom,
) -> impl IntoElement {
    let centre = {
        let board = board.clone();
        move || {
            board
                .rect()
                .map_or(Point::ZERO, |r| Point::new(r.width * 0.5, r.height * 0.5))
        }
    };
    // Each press *retargets* rather than writes: the spring keeps its position and velocity, so three
    // presses in a row are one movement to a further goal instead of three movements that each restart
    // from wherever the last one had got to.
    let zoom_out = {
        let zoom = zoom.clone();
        let centre = centre.clone();
        Rc::new(move || zoom.by(1.0 / STEP, centre())) as Rc<dyn Fn()>
    };
    let zoom_in = {
        let zoom = zoom.clone();
        let centre = centre.clone();
        Rc::new(move || zoom.by(STEP, centre())) as Rc<dyn Fn()>
    };
    // The one zoom that is a statement of where the view *is*, so it lands: the document's origin goes
    // back to the middle of the board at 100 %, and the spring is snapped to the same 100 % in the
    // same breath — a glide would be the view moving somewhere it already is.
    let reset = {
        let board = board.clone();
        let zoom = zoom.clone();
        let centre = centre.clone();
        Rc::new(move || {
            if let Some(rect) = board.rect() {
                zoom.land(1.0, centre());
                camera.set(centred(rect));
            }
        }) as Rc<dyn Fn()>
    };
    let clear = {
        let board = board.clone();
        Rc::new(move || {
            shapes.set(Vec::new());
            selected.set(None);
            if let Some(rect) = board.rect() {
                camera.set(centred(rect));
            }
        }) as Rc<dyn Fn()>
    };
    let percent = use_memo({
        let zoom = zoom.clone();
        move || zoom.percent()
    });
    view! {
        <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough">
        <col w="fill" h="fill" justify="end" items="start" p=18.0 hit-test="passthrough">
        <g key="zoom-bar">
            <Pill>
                <g key="zoom-out"><IconButton icon=Icon::Minus size=32.0 on-press=zoom_out /></g>
                <col w=54.0 h="fill" place="center">
                    <text fs=13.0 fw=500 color=INK>{percent}</text>
                </col>
                <g key="zoom-in"><IconButton icon=Icon::Plus size=32.0 on-press=zoom_in /></g>
                <g w=1.0 h=18.0 mx=3.0 fill=hairline() />
                <g key="recentre"><IconButton icon=Icon::Focus size=32.0 on-press=reset /></g>
                <g key="clear"><IconButton icon=Icon::Trash size=32.0 on-press=clear /></g>
            </Pill>
        </g>
        </col>
        </g>
    }
}

/// The button that opens the picker, floating at the bottom of the board's centre.
///
/// It carries the card above itself rather than living in a toolbar: the picker is chrome *about* the
/// board, so it opens where the button is, and a window with no titlebar has nothing to pin it to.
#[component]
pub fn AddShape(
    picker: Signal<bool>,
    hover: Signal<usize>,
    on_pick: Rc<dyn Fn(ShapeKind)>,
) -> impl IntoElement {
    let toggle = Rc::new(move || picker.set(!picker.get())) as Rc<dyn Fn()>;
    view! {
        <g absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough">
            <col w="fill" h="fill" justify="end" items="center" gap=10 pb=18.0 hit-test="passthrough">
            if picker.get() {
                <Picker hover=hover on-pick={on_pick.clone()} />
            }
            <col
                key="add-shape"
                w=34.0
                h=34.0
                rounded=999.0
                fill=Color::white_alpha(1.0)
                stroke=(1.0, hairline())
                shadow=float()
                place="center"
            >
                <IconButton
                    icon=Icon::Shapes
                    size=30.0
                    mark=Mark::On(picker)
                    on-press=toggle
                />
            </col>
            </col>
        </g>
    }
}
