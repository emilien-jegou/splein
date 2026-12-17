// Responsibility: The board's dot grid — the lattice under the world, as one masked surface.

//! A grid is the cheapest-looking thing in a canvas and the easiest to get wrong twice: as a layer it
//! has to be *derived* (a snapshot read subscribes to nothing and the grid stays empty), and as
//! geometry it has to be one drawing (a node per dot puts a thousand rows in the chunk the shapes
//! live in, and every camera change re-stamps them). Both mistakes were in this file's first
//! versions.
//!
//! It is neither any more. The lattice is a mask stage — a pitch, a dot radius and a phase — so the
//! grid is one quad whose fragment shader holds the dots: a pan writes two uniforms instead of
//! walking 1 400 subpaths, and the dots are analytic coverage, so a two-pixel dot is smooth at any
//! fraction of a pixel instead of being snapped onto whole ones to avoid grey corners.

use riode::foundation::viewport::Viewport;
use riode::foundation::Mask;
use riode::paint::props::{fill, mask};
use riode::prelude::*;

use super::chrome::*;

/// A dot's radius, logical px.
///
/// The lattice used to stamp a 2 × 2 square; a disc of radius 1.1 has the same weight on screen and no
/// corners to alias, which is the whole difference the coverage makes at this size.
const DOT_RADIUS: f32 = 1.1;

/// The lattice the camera and the window ask for, in viewport px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lattice {
    /// Spacing between dots, logical px.
    pitch: f32,
    /// Where the lattice's origin sits, logical px from the viewport's centre.
    phase: (f32, f32),
}

/// The lattice, from the camera and the window size.
///
/// The pitch doubles as the camera pulls back so the dots stay far enough apart to read as dots; that
/// is now the *only* reason it doubles, because the cost no longer grows with the count.
///
/// The phase is a lattice point's projection rather than a running total: the world origin is on the
/// lattice by construction, and the pitch is exactly one world step of the same doubling, so a pan
/// moves the phase by the pan and a zoom keeps every dot on the world point it was drawn over.
fn lattice(camera: Camera, view: Viewport) -> Lattice {
    let mut pitch = f64::from(GRID) * f64::from(camera.zoom);
    while pitch < 22.0 {
        pitch *= 2.0;
    }
    // `to_viewport` is the projection the shapes use, so the grid and the marks over it cannot
    // disagree about where the world is.
    let origin = camera.to_viewport(WorldPoint::new(0.0, 0.0));
    Lattice {
        pitch: pitch as f32,
        phase: (origin.x - view.w * 0.5, origin.y - view.h * 0.5),
    }
}

/// The dot grid: one masked surface over the viewport.
///
/// Derived from the camera *and the window size*, both signals — never from the board's resolved box,
/// which is a snapshot the reactive graph does not track. The version that read the box found it empty
/// on the first build, subscribed to nothing, and stayed empty for the life of the window.
///
/// Emitted by [`super::DotGrid`]'s only caller: `world.rs` composes it as the board's first layer.
#[component]
pub fn DotGrid(camera: Signal<Camera>) -> impl IntoElement {
    let view = use_window_size();
    let dots = use_memo(move || {
        let lattice = lattice(camera.get(), view.get());
        Mask::new(
            MaskDots::new(lattice.pitch, DOT_RADIUS).offset(lattice.phase.0, lattice.phase.1),
        )
    });
    view! {
        <g
            key="grid"
            absolute
            left=0.0
            top=0.0
            w="fill"
            h="fill"
            hit-test="passthrough"
            fill=DOT
            mask={move || dots.get()}
        />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At 100 % the pitch is the world step, and the phase is the world origin's projection.
    ///
    /// The two are the whole of the grid: a dot sits at every multiple of the step in world units, and
    /// those project to exactly the lattice the stage is handed.
    #[test]
    fn the_lattice_is_the_world_step_at_a_hundred_percent() {
        let view = Viewport::new(400.0, 300.0, 1.0);
        let lattice = lattice(Camera::IDENTITY, view);
        assert!(
            (lattice.pitch - GRID).abs() < 1e-4,
            "at 100 % the pitch is the step, got {}",
            lattice.pitch
        );
        // The identity projects the world origin onto the viewport's own origin, so the lattice's
        // origin is the viewport's centre.
        assert_eq!(lattice.phase, (-200.0, -150.0));
    }

    /// A pan moves the dots with the shapes drawn over them, one pitch per world step.
    #[test]
    fn a_pan_moves_the_lattice_with_the_world() {
        let view = Viewport::new(400.0, 300.0, 1.0);
        let moved = Camera::IDENTITY.with_origin(WorldPoint::new(40.0, -25.0));
        let lattice = lattice(moved, view);
        assert_eq!(
            lattice.phase,
            (-240.0, -125.0),
            "the world moved by (40, -25), so its origin projects that much further left and up"
        );
        // One world step along is one pitch along, so the dots land on the same world points the
        // camera says they do rather than on a lattice of their own.
        let step = f64::from(lattice.pitch) / f64::from(moved.zoom);
        let origin = moved.to_viewport(WorldPoint::new(0.0, 0.0));
        let along = moved.to_viewport(WorldPoint::new(step, 0.0));
        assert!(
            ((along.x - origin.x) - lattice.pitch).abs() < 1e-3,
            "one world step is not one pitch"
        );
    }

    /// Zoomed out, the pitch doubles rather than the dot count growing without bound.
    #[test]
    fn a_zoomed_out_camera_doubles_the_pitch() {
        let view = Viewport::new(400.0, 300.0, 1.0);
        let wide = Camera::IDENTITY.zoom_at(Point::new(200.0, 150.0), 0.02);
        let lattice = lattice(wide, view);
        assert!(
            lattice.pitch >= 22.0 && lattice.pitch < 44.0,
            "at 2 % the pitch should land in the readable band, got {}",
            lattice.pitch
        );
        // Still a whole number of world steps, or the dots would drift off their world points.
        let steps = lattice.pitch / (GRID * wide.zoom);
        assert!(
            (steps - steps.round()).abs() < 1e-4,
            "{steps} world steps is not a doubling"
        );
    }
}
