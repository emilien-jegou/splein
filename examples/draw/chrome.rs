// Responsibility: The demo's palette and the two pieces of chrome its surface reuses.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::icons::*;

/// The canvas.
pub const CANVAS: Color = Color::hex(0xFDFDFE);
/// Primary ink: the zoom percentage.
pub const INK: Color = Color::hex(0x1C1C1E);
/// Secondary ink: every glyph in the chrome.
/// Shapes drawn on the board and in the picker.
pub const SHAPE: Color = Color::hex(0x7EC0EE);
/// One dot of the board's grid.
pub const DOT: Color = Color::hex(0xC9C9CE);
/// The selection ring and its handles.
pub const SELECT: Color = Color::hex(0x0A84FF);
/// The board's grid pitch, in world units.
pub const GRID: f32 = 26.0;
/// No entry hovered — the value a group's hover signal holds when the pointer is over none of them.
pub const NO_ROW: usize = usize::MAX;
/// The smallest a shape can be dragged down to, in world units.
///
/// A world-unit floor rather than a screen one: the limit belongs to the document, so a shape resized
/// to its minimum at 25 % is the same shape when the view is zoomed back to 100 %.
pub const MIN_EXTENT: f64 = 8.0;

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

/// A hairline, at the alpha a separator wants rather than a colour.
#[must_use]
pub fn hairline() -> Color {
    Color::hex_alpha(0x000000, 0.08)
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

/// Which entry of a group carries a mark — the state a hover reduces to.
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

/// A square icon button, with a wash when it is held and a lighter one when the group is hovered.
///
/// `size` is the *button*: the mark inside is always its authored 24 points, centred, so an even
/// button leaves an integer inset and the strokes land where the icon file put them.
///
/// No hook: the wash is a closure over the *group's* signals, evaluated on the paint drain. The
/// accessible name comes from the mark it draws, so a button cannot be mislabelled.
#[component]
pub fn IconButton(
    icon: Icon,
    size: f32,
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
            // No `activate=`: every icon in this chrome does one thing and holds no gesture, and the
            // default derives the moment from exactly that — nothing in this chain can take the press
            // back, so the click is fired at the press and the card starts mounting under the finger.
            on:click={move |_| on_press()}
        >
            <Glyph icon=icon />
        </col>
    }
}

/// A horizontal pill holding buttons — the shape of both the zoom bar and the add button.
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
