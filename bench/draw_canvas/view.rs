// Responsibility: The demo's page — the whole window is one board, and every signal it owns.

//! There is no window drawn inside the window, and no chrome around the canvas. The page **is** the
//! application window: one board filling it, with three floating controls (the zoom bar bottom-left,
//! the shape button bottom-centre) and the selection drawn over the world.
//!
//! That is the whole demo. It exists to exercise the six things a canvas has to get right — create,
//! select, move, resize, pan/zoom, reset — against the real camera and the real tree, so that when
//! `<plane>` lands there is a surface that says whether it does them.
//!
//! One page owns every signal: the camera, the shapes, the selection, whether the picker is open, and
//! which cell is hovered. Nothing below it creates state, which is what lets the zoom bar, the picker
//! and the board drive the same camera without a handle registry. It reads **nothing that changes**
//! at build: a per-frame read here would rebuild the page and cost every child its hooks.

use riode::prelude::*;

use super::board::*;
use super::chrome::*;

#[component]
pub fn Page() -> impl IntoElement {
    let camera = use_camera(Camera::IDENTITY);
    let shapes = use_signal(Vec::new());
    let selected = use_signal(None::<usize>);
    let picker = use_signal(false);
    let hover = use_signal(NO_ROW);

    view! {
        <Board
            camera=camera
            shapes=shapes
            selected=selected
            picker=picker
            hover=hover
        />
    }
}
