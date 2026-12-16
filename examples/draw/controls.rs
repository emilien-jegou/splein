// Responsibility: The board's floating controls — the zoom bar, fit-to-content, and the corner cluster.

use std::rc::Rc;

use riode::dsl::ElementRef;
use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::icons::Icon;
use super::shapes::Placed;

/// The zoom bar: the percentage, the two steps, and fit-to-content.
///
/// Every button writes the camera through a pure operation on the camera it read, anchored at the
/// viewport's centre — the same shape a wheel notch uses, which is why a double-clicked `+` composes
/// instead of each press recomputing from a stale projection.
#[component]
pub fn ZoomBar(
    camera: Signal<Camera>,
    shapes: Signal<Vec<Placed>>,
    board: ElementRef,
) -> impl IntoElement {
    let centre = {
        let board = board.clone();
        move || {
            board
                .rect()
                .map_or(Point::ZERO, |r| Point::new(r.width * 0.5, r.height * 0.5))
        }
    };
    let zoom_out = {
        let centre = centre.clone();
        Rc::new(move || camera.set(camera.get().zoom_at(centre(), 1.0 / 1.25))) as Rc<dyn Fn()>
    };
    let zoom_in = Rc::new(move || camera.set(camera.get().zoom_at(centre(), 1.25))) as Rc<dyn Fn()>;
    let fit = {
        let board = board.clone();
        Rc::new(move || {
            let Some(rect) = board.rect() else {
                return;
            };
            camera.set(fitted(&shapes.get(), rect));
        }) as Rc<dyn Fn()>
    };
    let percent = use_memo(move || format!("{:.0}%", camera.get().zoom * 100.0));
    view! {
        <g absolute left=18.0 bottom=18.0>
            <row
                h=34
                rounded=999.0
                fill=Color::white_alpha(1.0)
                stroke=(1.0, hairline())
                shadow=float()
                items="center"
                px=3.0
                gap=1
            >
                <IconButton icon=Icon::Minus size=28.0 tint=BODY on-press=zoom_out />
                <col w=54.0 h="fill" place="center">
                    <text fs=13.0 fw=500 color=INK>{percent}</text>
                </col>
                <IconButton icon=Icon::Plus size=28.0 tint=BODY on-press=zoom_in />
                <g w=1.0 h=18.0 mx=3.0 fill=hairline() />
                <IconButton icon=Icon::Fit size=28.0 tint=BODY on-press=fit />
            </row>
        </g>
    }
}

/// The bottom-right cluster: the connect mark and the grid mark.
#[component]
pub fn CornerTools() -> impl IntoElement {
    view! {
        <Pill>
            <IconButton icon=Icon::Cursor size=28.0 tint=BODY on-press={Rc::new(|| {}) as Rc<dyn Fn()>} />
            <IconButton icon=Icon::Grid size=28.0 tint=BODY on-press={Rc::new(|| {}) as Rc<dyn Fn()>} />
        </Pill>
    }
}

/// A camera framing every shape with a margin — what `<plane>` will offer as `fit`.
///
/// It takes the viewport rect rather than reading one, because the answer depends on the plane's box
/// and on nothing else: a camera is a value, so framing is arithmetic, not a method on a live view.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a zoom factor is an f32 scale; the framing arithmetic is f64 so a 1e8-deep world fits"
)]
pub fn fitted(shapes: &[Placed], rect: ResolvedRect) -> Camera {
    let Some(first) = shapes.first() else {
        return Camera::IDENTITY;
    };
    let (mut low, mut high) = (
        WorldPoint::new(first.x, first.y),
        WorldPoint::new(first.x + first.w, first.y + first.h),
    );
    for shape in shapes {
        low.x = low.x.min(shape.x);
        low.y = low.y.min(shape.y);
        high.x = high.x.max(shape.x + shape.w);
        high.y = high.y.max(shape.y + shape.h);
    }
    let margin = 90.0;
    let world_w = (high.x - low.x + margin * 2.0).max(1.0);
    let world_h = (high.y - low.y + margin * 2.0).max(1.0);
    let zoom = (f64::from(rect.width) / world_w)
        .min(f64::from(rect.height) / world_h)
        .clamp(0.02, 8.0) as f32;
    let centre = WorldPoint::new((low.x + high.x) * 0.5, (low.y + high.y) * 0.5);
    Camera {
        origin: WorldPoint::new(
            centre.x - f64::from(rect.width) * 0.5 / f64::from(zoom),
            centre.y - f64::from(rect.height) * 0.5 / f64::from(zoom),
        ),
        zoom,
    }
}
