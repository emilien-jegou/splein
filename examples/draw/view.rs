// Responsibility: The demo's page — the window card, its state, and the composition of every surface.

//! One page owns every signal: the camera, the shapes, the selection, which rail and which card are
//! open, and which tool is held. Nothing below it creates state, which is what lets the zoom bar, the
//! picker and the board drive the same camera without a handle registry.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, stroke};
use riode::prelude::*;

use super::board::*;
use super::chrome::*;
use super::picker::*;
use super::shapes::{self, Placed, ShapeKind};
use super::sidebar::*;
use super::toolbar::*;

/// The window's own padding from the desktop edge.
const INSET: f32 = 26.0;

#[component]
pub fn Page() -> impl IntoElement {
    let camera = use_signal(Camera::IDENTITY);
    let shapes = use_signal(shapes::seed());
    let selected = use_signal(None::<usize>);
    let rail = use_signal(true);
    let picker = use_signal(true);
    let tool = use_signal(SHAPE_TOOL);
    let category = use_signal(0usize);
    let window = use_window_size();

    // A picked shape lands at the world point behind the middle of the board, so it arrives where the
    // eye already is instead of at the world origin, which may be far off screen.
    let place = {
        let rail = rail;
        Rc::new(move |kind: ShapeKind| {
            let size = window.get();
            let rail_width = if rail.get() { RAIL_WIDTH } else { 0.0 };
            let middle = Point::new(
                (size.w - rail_width) * 0.5 - INSET * 0.5,
                (size.h - BAR_HEIGHT) * 0.5 - INSET,
            );
            let at = camera.get().to_world(middle);
            shapes.update(|list| list.push(Placed::at(kind, at.x, at.y)));
            picker.set(false);
        }) as Rc<dyn Fn(ShapeKind)>
    };
    let dismiss = Rc::new(move || picker.set(false)) as Rc<dyn Fn()>;

    view! {
        <col w="fill" h="fill" fill=DESK p=INSET place="center">
            <col
                w="fill"
                h="fill"
                rounded=26.0
                fill=WINDOW
                clip
                stroke=(1.0, Color::hex_alpha(0x000000, 0.1))
            >
                <Titlebar tool=tool picker=picker sidebar=rail />
                <Rule />
                <row w="fill" h="fill">
                    if rail.get() {
                        <Sidebar />
                    }
                    <g w="fill" h="fill" clip>
                        <Board camera=camera shapes=shapes selected=selected />
                    </g>
                </row>
                if picker.get() {
                    <Picker chosen=category on-pick={place.clone()} on-dismiss={dismiss.clone()} />
                }
            </col>
        </col>
    }
}
