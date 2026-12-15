// Responsibility: The measurement page and card a port's reach is calibrated against.

use riode::foundation::{Geo, LayerPaint, Point, ResolvedRect};
use riode::paint::Fill;
use riode::paint::Shape;
use riode::scene::command::{LayerId, SceneCommand};
use riode::scene::scene::Scene;

pub(super) const W: u32 = 900;
pub(super) const H: u32 = 700;
/// The corner radius every measured card wears: without a shape the ports' lens geometry
/// degenerates to a flat interior and their reach collapses to zero.
const RADIUS: f32 = 28.0;
/// The cards the ports are measured on, placed with room on every side for the widest oracle.
/// The pair brackets the demo's glass cards; nothing here is a constant of a port.
pub(super) const CARDS: [(f32, f32); 2] = [(160.0, 120.0), (320.0, 240.0)];
/// Top-left of every card on the measurement surface.
const AT: (f32, f32) = (250.0, 230.0);
/// Backdrop stripes, logical px. Narrower than any reach under test, so every offset crosses one.
const STRIPE: f32 = 6.0;
/// The page the history frame paints: a colour no measured frame contains, so a read that
/// leaves the copied region cannot be mistaken for the backdrop.
pub(super) const HISTORY: u32 = 0xE010A0;
/// Enough reach that the history frame's copy covers the whole surface.
pub(super) const HISTORY_REACH: f32 = 800.0;

/// One measured card.
#[derive(Clone, Copy)]
pub(super) struct Card {
    pub w: f32,
    pub h: f32,
}

impl Card {
    pub(super) fn rect(self) -> ResolvedRect {
        ResolvedRect::builder()
            .x(AT.0)
            .y(AT.1)
            .width(self.w)
            .height(self.h)
            .build()
    }

    /// The geometry a port resolves its handles against: the card box and its corners.
    pub(super) fn geo(self) -> Geo {
        Geo::new([self.w, self.h], [RADIUS; 4], 0.0)
    }
}

/// What is behind the card.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    /// 6 px stripes: every tap offset lands on an edge.
    Stripes,
    /// Flat magenta: the slot's history, so a read beyond the copied region is unmistakable.
    History,
}

/// One page and one card wearing the paint under test.
pub(super) fn scene(
    paint: &dyn Fn(f32) -> LayerPaint,
    inset: f32,
    card: Card,
    page: Page,
) -> Scene {
    let mut scene = Scene::new();
    let viewport = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(W as f32)
        .height(H as f32)
        .build();
    let mut chunk = scene.new_chunk(viewport, Point::ZERO);
    let surface = |rect: ResolvedRect, color: u32| SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Fill::solid(color).into()),
            ..LayerPaint::default()
        },
    };
    chunk.push(surface(viewport, 0x101014));
    if page == Page::Stripes {
        let mut x = 0.0;
        let mut stripe = 0;
        while x < W as f32 {
            let rect = ResolvedRect::builder()
                .x(x)
                .y(0.0)
                .width(STRIPE.min(W as f32 - x))
                .height(H as f32)
                .build();
            let color = if stripe % 2 == 0 { 0xF0F0F0 } else { 0x101014 };
            chunk.push(surface(rect, color));
            x += STRIPE;
            stripe += 1;
        }
    } else {
        chunk.push(surface(viewport, HISTORY));
    }
    let mut wear = paint(inset);
    wear.shape = Some(Shape::rounded(RADIUS));
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: card.rect(),
        extent: card.rect(),
        paint: wear,
    });
    let mark = ResolvedRect::builder()
        .x(AT.0 + 24.0)
        .y(AT.1 + 20.0)
        .width(60.0)
        .height(14.0)
        .build();
    chunk.push(surface(mark, 0x405060));
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}
