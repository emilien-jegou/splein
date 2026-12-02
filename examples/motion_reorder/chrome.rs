// Responsibility: Vercel-dark page chrome for this demo only.

use riode::prelude::*;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;

use crate::motion_ui::EyebrowProps;
// The glob carries `Eyebrow_attr` — the component's attribute dispatch (T6.2).
#[allow(unused_imports)]
use crate::motion_ui::*;

/// Vercel page background.
pub(super) const VERCEL_BG: u32 = 0x000000;
/// Vercel card surface.
pub(super) const VERCEL_SURFACE: u32 = 0x0A0A0A;
/// Vercel secondary text.
pub(super) const VERCEL_GRAY: u32 = 0xA1A1A1;
/// Vercel row pill.
pub(super) const VERCEL_PILL: u32 = 0x171717;

/// Hairline border for dark surfaces.
pub(super) fn hairline_dark() -> Color {
    Color::white_alpha(0.12)
}

/// Page heading in white.
#[component]
pub fn WhiteHeading(title: &'static str) -> impl IntoElement {
    view! {
        <text s=24 weight=700 color={Color::WHITE} selectable>{title}</text>
    }
}

/// Muted body copy in Vercel gray.
#[component]
pub fn GrayBlurb(copy: &'static str) -> impl IntoElement {
    view! {
        <text s=13 lh=20.0 color={VERCEL_GRAY} w="fill" selectable>{copy}</text>
    }
}

/// Label and value stacked, Vercel style: gray label, white value.
#[component]
pub fn VercelStat(label: &'static str, value: &'static str) -> impl IntoElement {
    view! {
        <g col gap=2>
            <Eyebrow label={label} />
            <text s=13 weight=500 color={Color::WHITE}>{value}</text>
        </g>
    }
}

/// Fixed-height card header holding two elements apart.
#[component]
pub fn VercelStrip(left: Element, right: Element) -> impl IntoElement {
    view! {
        <g row w="fill" h=52 align_v="center" mx=20>
            {left}
            <g w="fill" />
            {right}
        </g>
    }
}

/// Dark card holding a labelled header, a hairline and the list body.
#[component]
pub fn VercelPanel(head: Element, children: Vec<Element>) -> impl IntoElement {
    view! {
        <g
            col
            w="fill"
            h="fill"
            rounded=16
            fill={VERCEL_SURFACE}
            after_children={Stroke::new(1.0, hairline_dark())}
        >
            {head}
            <g w="fill" h=1 fill={hairline_dark()} />
            <g col w="fill" h="fill" m=20>{children}</g>
        </g>
    }
}

/// Page shell: dark header block, hairline, then the bounded content area.
#[component]
pub fn VercelShell(
    eyebrow_label: &'static str,
    title: &'static str,
    copy: &'static str,
    children: Vec<Element>,
) -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" fill={VERCEL_BG}>
            <g col w="fill" gap=8 mx=28 mt=28 mb=20>
                <Eyebrow label={eyebrow_label} />
                <WhiteHeading title={title} />
                <GrayBlurb copy={copy} />
            </g>
            <g w="fill" h=1 fill={hairline_dark()} />
            <g col w="fill" h="fill" clip m=24>{children}</g>
        </g>
    }
}
