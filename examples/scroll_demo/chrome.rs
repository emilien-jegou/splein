// Responsibility: Scroll-demo design-system chrome, color palette, labels, and outer shell framing.

use riode::riode_input::SelectionTheme;
use riode::{dsl::GroupElement, prelude::*};
use riode_primitives::props::fill;
use riode_primitives::Fill;

pub const PAGE: u32 = 0xF4F5F7;
pub const SURFACE: u32 = 0xFFFFFF;
pub const INK: u32 = 0x0A0A0A;
pub const BODY: u32 = 0x7B7B7B;
pub const MUTED: u32 = 0x999999;
pub const HAIRLINE: u32 = 0x08090C;

pub fn hairline() -> GroupElement {
    view! {
        <g w="fill" h=1 fill={Color::hex_alpha(HAIRLINE, 0.06)} />
    }
}

/// The demo's selection and caret materials, from the client theme rather than hand-built.
pub fn selection_theme() -> SelectionTheme {
    SelectionTheme::new(Color::hex(0x0078D6), Color::hex(INK))
}

/// Band for a window with the keyboard focus. A background window passes `false` and gets the
/// receded alpha, which is the browser rule.
pub fn selection_ink_active(window_active: bool) -> Chain {
    selection_theme().selection_fill(window_active)
}

pub fn selection_ink() -> Chain {
    selection_ink_active(true)
}

/// Caret material for the selection showcase: the body ink at full alpha, the
/// way a browser paints `caret-color: auto`.
pub fn caret_ink() -> Chain {
    selection_theme().caret_fill()
}

pub fn thumb_ink() -> Chain {
    Fill::solid(Color::hex_alpha(0x0A0A0A, 0.5)).into()
}

#[component]
pub fn Eyebrow(label: &'static str) -> impl IntoElement {
    view! {
        <text fs=11 w=700 color={MUTED}>{label}</text>
    }
}

#[component]
pub fn Heading(title: &'static str) -> impl IntoElement {
    view! {
        <text
            fs=24
            w=700
            color={INK}
            selectable
            selection_fill={selection_ink()}
        >{title}</text>
    }
}

#[component]
pub fn Blurb(copy: &'static str) -> impl IntoElement {
    view! {
        <text
            fs=13
            lh=20.0
            color={BODY}
            w="fill"
            selectable
            selection_fill={selection_ink()}
        >{copy}</text>
    }
}

#[component]
pub fn Content(children: Vec<Element>) -> impl IntoElement {
    view! {
        <col w="fill" h="fill" clip m=24>
            {children}
        </col>
    }
}

#[component]
pub fn Shell(
    eyebrow_label: &'static str,
    title: &'static str,
    copy: &'static str,
    children: Vec<Element>,
) -> impl IntoElement {
    view! {
        <col w="fill" h="fill" fill={PAGE}>
            <col w="fill" gap=8 mx=28 mt=28 mb=20>
                <Eyebrow label={eyebrow_label} />
                <Heading title={title} />
                <Blurb copy={copy} />
            </col>
            {hairline()}
            <Content>{children}</Content>
        </col>
    }
}
