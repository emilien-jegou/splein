// Responsibility: The demo's palette and the pieces of chrome every surface reuses.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::icons::*;

/// The window's own surface.
pub const WINDOW: Color = Color::hex(0xFBFBFC);
/// The sidebar's recessed surface.
pub const RAIL: Color = Color::hex(0xF5F5F7);
/// The canvas, a touch lighter than the window so the board reads as the page.
pub const CANVAS: Color = Color::hex(0xFDFDFE);
/// Primary ink.
pub const INK: Color = Color::hex(0x1C1C1E);
/// Secondary ink: body labels, the zoom percentage.
pub const BODY: Color = Color::hex(0x3A3A3C);
/// Tertiary ink: counts, placeholders, the search prompt.
pub const MUTED: Color = Color::hex(0x8E8E93);
/// The one accent: the selected category pill and nothing else.
pub const ACCENT: Color = Color::hex(0x0FC7F5);
/// Shapes drawn on the board and in the picker.
pub const SHAPE: Color = Color::hex(0x7EC0EE);
/// One dot of the board's grid.
pub const DOT: Color = Color::hex(0xC9C9CE);
/// The selection ring.
pub const SELECT: Color = Color::hex(0x0A84FF);
/// A held button's wash.
///
/// A function, not a constant: the alpha is computed, and a hand-spelled RGBA would be a second
/// place the tint lives.
#[must_use]
pub fn held() -> Color {
    Color::hex_alpha(0x000000, 0.07)
}

/// A hovered row's wash.
#[must_use]
pub fn shown() -> Color {
    Color::hex_alpha(0x000000, 0.04)
}

/// The width of the sidebar when it is open, in logical points.
pub const RAIL_WIDTH: f32 = 214.0;
/// The titlebar's height.
pub const BAR_HEIGHT: f32 = 52.0;
/// The board's grid pitch, in world units.
pub const GRID: f32 = 26.0;
/// No entry hovered — the value a group's hover signal holds when the pointer is over none of them.
pub const NO_ROW: usize = usize::MAX;

/// A hairline, at the alpha a separator wants rather than a colour.
///
/// A function because the alpha is computed: `Color::hex_alpha` is not `const`, and a hand-spelled
/// RGBA would be a second place the tint lives.
#[must_use]
pub fn hairline() -> Color {
    Color::hex_alpha(0x000000, 0.08)
}

/// A 1-point separator in the shared hairline colour.
#[component]
pub fn Rule() -> impl IntoElement {
    view! {
        <g w="fill" h=1.0 fill=hairline() />
    }
}

/// The hairline-plus-soft-shadow every floating card carries.
pub fn float() -> Shadow {
    Shadow::web_like()
        .offset_x(0.0)
        .offset_y(5.0)
        .blur(22.0)
        .spread(0.0)
        .color(Color::hex_alpha(0x101828, 0.14))
        .call()
}

/// Which entry of a group carries a mark — the state a hover or a held tool reduces to.
///
/// One index signal per group, rather than a signal per row. That is not only cheaper: a hook inside
/// every row of a card that can be rebuilt is a hook whose state outlives its owner, and the paint
/// drain then reads a disposed handle. The group owns the state; a row is told where to look.
#[derive(Clone, Copy)]
pub enum Mark {
    /// Nothing is marked.
    None,
    /// The marked entry's index, in the group's signal.
    At(Signal<usize>, usize),
    /// A plain on/off.
    On(Signal<bool>),
}

impl Mark {
    /// Whether this entry is the marked one, read now.
    fn holds(self) -> bool {
        match self {
            Self::None => false,
            Self::At(state, index) => state.get() == index,
            Self::On(state) => state.get(),
        }
    }
}

/// A round colour well with a white glyph inside — the sidebar's one repeated mark.
#[component]
pub fn Badge(tint: Color, icon: Icon) -> impl IntoElement {
    view! {
        <col w=21 h=21 rounded=999.0 fill=tint place="center" clip>
            <Glyph icon=icon size=11.0 tint=Color::white_alpha(1.0) weight=1.9 />
        </col>
    }
}

/// A square icon button, with a wash when it is held and a lighter one when the group is hovered.
///
/// No hook: the wash is a closure over the *group's* signals, evaluated on the paint drain. A text
/// label beside it re-reads the same signal and cannot disagree.
#[component]
pub fn IconButton(
    icon: Icon,
    size: f32,
    tint: Color,
    mark: Option<Mark>,
    hover: Option<Mark>,
    on_press: Rc<dyn Fn()>,
) -> impl IntoElement {
    let wash = move || {
        Paint::Solid(if mark.is_some_and(Mark::holds) {
            held()
        } else if hover.is_some_and(Mark::holds) {
            shown()
        } else {
            Color::TRANSPARENT
        })
    };
    view! {
        <col
            w=size
            h=size
            rounded=7.0
            fill=wash
            place="center"
            cursor="pointer"
            role="button"
            label={icon.name()}
            on:click={move |_| on_press()}
        >
            <Glyph icon=icon size=size * 0.58 tint=tint weight=1.7 />
        </col>
    }
}

/// A horizontal pill holding buttons — the shape of both the toolbar and the zoom bar.
#[component]
pub fn Pill(children: Vec<Element>) -> impl IntoElement {
    view! {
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
            {children}
        </row>
    }
}
