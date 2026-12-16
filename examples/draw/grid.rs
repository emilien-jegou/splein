// Responsibility: The board's dot grid — the lattice under the world, as one path.

//! A grid is the cheapest-looking thing in a canvas and the easiest to get wrong twice: as a layer it
//! has to be *derived* (a snapshot read subscribes to nothing and the grid stays empty), and as
//! geometry it has to be one drawing (a node per dot puts a thousand rows in the chunk the shapes live
//! in, and every shape change re-stamps them). Both mistakes were in this file's first versions.

use riode::foundation::path::{PathData, Segment as PathSegment};
use riode::foundation::viewport::Viewport;
use riode::prelude::*;

use super::chrome::*;

/// The grid, as one path: a small square per lattice point inside the viewport.
///
/// One `PathData`, not one node per dot. A dot grid at a 26-point pitch is ~1 400 nodes on a 1 400 ×
/// 900 window, and every one of them is a node in the chunk the shapes live in — so adding a shape
/// re-stamped 1 400 rounded rects with it, which is what the hitch on `+` was. A grid is one drawing;
/// the tessellator does not care how many subpaths it holds.
fn lattice(camera: Camera, view: Viewport) -> PathData {
    let mut pitch = f64::from(GRID) * f64::from(camera.zoom);
    let mut step = f64::from(GRID);
    // The pitch doubles as the camera pulls back so the dot count stays bounded at any zoom, which is
    // the one place the demo has to be careful: this is the per-node cost `WorldWindow` exists to
    // avoid for content, and a grid does not get to be the 4 000-node exception.
    while pitch < 22.0 {
        pitch *= 2.0;
        step *= 2.0;
    }
    let (w, h) = (view.w, view.h);
    let low = camera.to_world(Point::new(0.0, 0.0));
    let high = camera.to_world(Point::new(w, h));
    let mut segments = Vec::new();
    let mut y = (low.y / step).floor() * step;
    while y <= high.y {
        let mut x = (low.x / step).floor() * step;
        while x <= high.x {
            let p = camera.to_viewport(WorldPoint::new(x, y));
            // A dot is a two-point square, and it is snapped to whole points on purpose: a square
            // straddling a fractional coordinate is antialiased into four grey corners, which is what
            // made the lattice read as dust at 100 % and worse at any other zoom. The snap is on the
            // *dot*, not on the lattice: the pitch stays in world units, so the grid still tracks the
            // camera instead of crawling.
            let (l, t) = ((p.x - 1.0).round(), (p.y - 1.0).round());
            segments.push(PathSegment::MoveTo(l, t));
            segments.push(PathSegment::LineTo(l + 2.0, t));
            segments.push(PathSegment::LineTo(l + 2.0, t + 2.0));
            segments.push(PathSegment::LineTo(l, t + 2.0));
            segments.push(PathSegment::Close);
            x += step;
        }
        y += step;
    }
    PathData { segments }
}

/// The dot grid: one path over the viewport.
///
/// Derived from the camera *and the window size*, both signals — never from the board's resolved box,
/// which is a snapshot the reactive graph does not track. The version that read the box found it empty
/// on the first build, subscribed to nothing, and stayed empty for the life of the window.
///
/// Emitted by [`super::DotGrid`]'s only caller: `world.rs` composes it as the board's first layer.
#[component]
pub fn DotGrid(camera: Signal<Camera>) -> impl IntoElement {
    let view = use_window_size();
    let dots = use_memo(move || lattice(camera.get(), view.get()));
    view! {
        <g key="grid" absolute left=0.0 top=0.0 w="fill" h="fill" hit-test="passthrough">
            <vec w={view.get().w} h={view.get().h} d={dots.get()} fill=DOT />
        </g>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A viewport at 100 % is covered in dots, and every one of them is inside the box: the grid is
    /// one path, so a mistake here paints a lattice off the edge instead of an empty layer nobody
    /// notices.
    #[test]
    fn the_grid_is_one_path_of_dots_inside_the_viewport() {
        let view = Viewport::new(400.0, 300.0, 1.0);
        let path = lattice(Camera::IDENTITY, view);
        // A 26-point pitch over 400 × 300 is about 15 × 11 dots, five segments each.
        let dots = path.segments.len() / 5;
        assert!(
            (120..260).contains(&dots),
            "a 400 × 300 board at 100 % should hold around 180 dots, got {dots}"
        );
        for segment in &path.segments {
            if let PathSegment::MoveTo(x, y) = segment {
                assert!(
                    *x >= -2.0 && *y >= -2.0 && *x <= view.w + 2.0 && *y <= view.h + 2.0,
                    "a dot at ({x}, {y}) is outside a {} × {} viewport",
                    view.w,
                    view.h
                );
            }
        }
    }

    /// Zoomed out, the pitch doubles instead of the count growing without bound — the grid is the one
    /// layer re-derived on every camera change, not the one allowed to bloat.
    #[test]
    fn a_zoomed_out_camera_keeps_the_dot_count_bounded() {
        let view = Viewport::new(400.0, 300.0, 1.0);
        let wide = Camera::IDENTITY.zoom_at(Point::new(200.0, 150.0), 0.02);
        let dots = lattice(wide, view).segments.len() / 5;
        assert!(
            dots < 900,
            "a camera at 2 % painted {dots} dots; the pitch should have doubled"
        );
    }
}
