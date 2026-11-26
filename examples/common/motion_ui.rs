// Responsibility: Shared light design system and page shells for the motion demos.

#![allow(dead_code)]

use riode::prelude::*;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;

/// Tinted application background.
pub(super) const PAGE: u32 = 0xF4F5F7;
/// Card surface.
pub(super) const SURFACE: u32 = 0xFFFFFF;
/// Heading ink.
pub(super) const INK: u32 = 0x0A0A0A;
/// Body copy grey.
pub(super) const BODY: u32 = 0x7B7B7B;
/// Secondary label grey.
pub(super) const MUTED: u32 = 0x999999;
/// Accent used for motion indicators.
pub(super) const ACCENT: u32 = 0x1019EC;
/// Hairline source ink.
pub(super) const HAIRLINE: u32 = 0x08090C;
/// Dark chip and arena surface.
pub(super) const CHIP: u32 = 0x0A0A0A;

/// One-pixel separator in the shared hairline colour.
pub(super) fn hairline() -> Color {
    Color::hex_alpha(HAIRLINE, 0.06)
}

/// Uppercase eyebrow label; pass an already-uppercased literal.
#[component]
pub fn Eyebrow(label: &'static str) -> impl IntoElement {
    view! {
        <text s=11 weight=700 color={MUTED}>{label}</text>
    }
}

/// Page heading.
///
/// Selectable body content: headings carry no handlers, so selecting never
/// swallows a click.
#[component]
pub fn Heading(title: &'static str) -> impl IntoElement {
    view! {
        <text s=24 weight=700 color={INK} selectable>{title}</text>
    }
}

/// Muted body copy wrapping inside its container.
#[component]
pub fn Blurb(copy: &'static str) -> impl IntoElement {
    view! {
        <text s=13 lh=20.0 color={BODY} w="fill" selectable>{copy}</text>
    }
}

/// Label and value stacked with the shared spacing rhythm.
#[component]
pub fn Stat(label: &'static str, value: &'static str) -> impl IntoElement {
    view! {
        <g col gap=2>
            <Eyebrow label={label} />
            <text s=13 weight=500 color={INK}>{value}</text>
        </g>
    }
}

/// Fixed-height card header holding two elements apart.
#[component]
pub fn Strip(left: Element, right: Element) -> impl IntoElement {
    view! {
        <g row w="fill" h=52 align_v="center" mx=20>
            {left}
            <g w="fill" />
            {right}
        </g>
    }
}

/// Dark inset arena that bounds a moving element's travel.
#[component]
pub fn Arena(children: Vec<Element>) -> impl IntoElement {
    view! {
        <g
            col
            w="fill"
            h="fill"
            rounded=12
            clip
            fill={CHIP}
            after_children={Stroke::new(1.0, Color::white_alpha(0.08))}
        >
            <g col w="fill" h="fill" m=16 align_v="center">
                {children}
            </g>
        </g>
    }
}

/// Dark status chip carrying a live label, in the floating-HUD idiom.
#[component]
pub fn StatusChip(children: Vec<Element>) -> impl IntoElement {
    view! {
        <g
            row
            w="fit"
            h=26
            rounded=999
            fill={CHIP}
            after_children={Stroke::new(1.0, Color::white_alpha(0.15))}
            align_v="center"
        >
            <g h="fill" align_v="center" mx=12>{children}</g>
        </g>
    }
}

/// White card holding a labelled header, a hairline and a bounded arena.
#[component]
pub fn Panel(head: Element, children: Vec<Element>) -> impl IntoElement {
    view! {
        <g
            col
            w="fill"
            h="fill"
            rounded=16
            fill={SURFACE}
            after_children={Stroke::new(1.0, hairline())}
        >
            {head}
            <g w="fill" h=1 fill={hairline()} />
            <g w="fill" h="fill" m=20>
                <Arena>{children}</Arena>
            </g>
        </g>
    }
}

/// Height-filling content area beneath the header; clipped so nothing paints past it.
#[component]
pub fn Content(children: Vec<Element>) -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" clip m=24>
            {children}
        </g>
    }
}

/// Page shell: header block, hairline, then the bounded content area.
#[component]
pub fn Shell(
    eyebrow_label: &'static str,
    title: &'static str,
    copy: &'static str,
    children: Vec<Element>,
) -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" fill={PAGE}>
            <g col w="fill" gap=8 mx=28 mt=28 mb=20>
                <Eyebrow label={eyebrow_label} />
                <Heading title={title} />
                <Blurb copy={copy} />
            </g>
            <g w="fill" h=1 fill={hairline()} />
            <Content>{children}</Content>
        </g>
    }
}
