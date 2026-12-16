// Responsibility: The demo's page — the window's own surface and every signal the demo owns.

//! There is no window drawn inside the window. This page **is** the application window: a titlebar
//! across its top, a rail down its left, and the board filling everything else. The traffic lights
//! belong to the compositor, and a rounded card floating on a fake desktop was a picture of a window
//! rather than a window.
//!
//! One page owns every signal: the camera, the shapes, the selection, which rail and which card are
//! open, and which tool is held. Nothing below it creates state, which is what lets the zoom bar, the
//! picker and the board drive the same camera without a handle registry.
//!
//! It reads **nothing that changes**, and that is deliberate: `use_window_size()` used to be read
//! here to place a picked shape at the middle of the board, which made the page rebuild on the first
//! frame and remount every child — and a remount costs each of them its hook state. The board knows
//! its own rect, so it places what the picker gives it.

use riode::prelude::*;

use super::board::*;
use super::chrome::*;
use super::shapes;
use super::sidebar::*;
use super::toolbar::*;

#[component]
pub fn Page() -> impl IntoElement {
    let camera = use_signal(Camera::IDENTITY);
    let shapes = use_signal(shapes::seed());
    let selected = use_signal(None::<usize>);
    let rail = use_signal(true);
    let picker = use_signal(true);
    let tool = use_signal(SHAPE_TOOL);
    let tool_hover = use_signal(NO_ROW);
    let rail_hover = use_signal(NO_ROW);

    view! {
        <col w="fill" h="fill" fill=WINDOW clip>
            <Titlebar tool=tool tool-hover=tool_hover picker=picker sidebar=rail />
            <g w="fill" h=1.0 fill=hairline() />
            <row w="fill" h="fill" gap=0>
                if rail.get() {
                    <Sidebar hover=rail_hover />
                    <g w=1.0 h="fill" fill=hairline() />
                }
                <g w="fill" h="fill" clip>
                    <Board
                        camera=camera
                        shapes=shapes
                        selected=selected
                        picker=picker
                    />
                </g>
            </row>
        </col>
    }
}
