// Responsibility: The draw demo's palette and the pieces of chrome every surface reuses.

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use std::rc::Rc;

use super::icons::*;

/// The desktop the window card floats on.
pub const DESK: Color = Color::hex(0xE9EAEE);
/// The window card's own surface.
pub const WINDOW: Color = Color::hex(0xFBFBFC);
/// The sidebar's recessed surface.
pub const RAIL: Color = Color::hex(0xF5F5F7);
/// The canvas, a touch lighter than the window so the board reads as the page.
pub const CANVAS: Color = Color::hex(0xFDFDFE);
/// Primary ink.
pub const INK: Color = Color::hex(0x1C1C1E);
/// Secondary ink: unselected category labels, the zoom percentage.
pub const BODY: Color = Color::hex(0x3A3A3C);
/// Tertiary ink: counts, placeholders, the search prompt.
pub const MUTED: Color = Color::hex(0x8E8E93);
/// A hairline, at the alpha a separator wants rather than a colour.
///
/// A function rather than a constant because the alpha is computed: `Color::hex_alpha` is not `const`,
/// and a literal RGBA spelled by hand would be a second place the tint lives.
#[must_use]
pub fn hairline() -> Color {
    Color::hex_alpha(0x000000, 0.08)
}
/// The one accent: the selected category pill and nothing else.
pub const ACCENT: Color = Color::hex(0x0FC7F5);
/// Shapes drawn on the board and in the picker.
pub const SHAPE: Color = Color::hex(0x7EC0EE);
/// One dot of the board's grid.
pub const DOT: Color = Color::hex(0xC9C9CE);
/// The selection ring.
pub const SELECT: Color = Color::hex(0x0A84FF);

/// The width of the sidebar when it is open, in logical points.
pub const RAIL_WIDTH: f32 = 212.0;
/// The titlebar's height.
pub const BAR_HEIGHT: f32 = 52.0;
/// The board's grid pitch, in world units.
pub const GRID: f32 = 26.0;

/// A 1-point separator in the shared hairline colour.
#[component]
pub fn Rule() -> impl IntoElement {
    view! {
        <g w="fill" h=1 fill=hairline() />
    }
}

/// The hairline-plus-soft-shadow every floating card carries.
pub fn float() -> Shadow {
    Shadow::web_like()
        .offset_x(0.0)
        .offset_y(5.0)
        .blur(20.0)
        .spread(0.0)
        .color(Color::hex_alpha(0x101828, 0.13))
        .call()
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

/// A square icon button with a hover wash, and an optional held tint.
///
/// The hover is the component's own signal and the wash is derived from it, so a screen of these
/// needs no parent to track which one the pointer is over, and a held state still re-paints when the
/// prop changes — a value read in the body would have been frozen at mount.
#[component]
pub fn IconButton(
    icon: Icon,
    size: f32,
    tint: Color,
    active: Option<Computed<bool>>,
    on_press: Rc<dyn Fn()>,
) -> impl IntoElement {
    let hover = use_signal(false);
    let wash = hover.map(move |hovering| {
        let held = active.as_ref().is_some_and(|on| on.get());
        match (held, hovering) {
            (true, _) => Color::hex_alpha(0x000000, 0.075),
            (false, true) => Color::hex_alpha(0x000000, 0.04),
            (false, false) => Color::TRANSPARENT,
        }
    });
    view! {
        <col
            w=size
            h=size
            rounded=7.0
            fill=wash
            place="center"
            cursor="pointer"
            on:pointer-enter={move |_| hover.set(true)}
            on:pointer-leave={move |_| hover.set(false)}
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
