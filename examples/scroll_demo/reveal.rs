// Responsibility: Scroll-demo tab-reveal row — focusable stops spread through one viewport, so Tab has to scroll each into view.

use super::chrome::*;
use super::rows::{SCROLL_VIEW_ROW_COUNT, SCROLL_VIEW_ROW_HEIGHT};
use riode::prelude::*;
use riode::riode_primitives::input::{FocusableProps, InputController};
use std::rc::Rc;

/// One name per revealed row. Static because a tab stop's identity is its name, and a stable name
/// is what lets the registry keep its slot across a rebuild.
const STOPS: [&str; 6] = [
    "reveal-a", "reveal-b", "reveal-c", "reveal-d", "reveal-e", "reveal-f",
];

/// One content row: every fourth row is a tab stop, the rest is filler. Built in Rust rather than
/// as a flow node because `index` is a row fact fixed for this slot's whole life, so there is
/// nothing for a branch to re-evaluate.
#[component]
fn RevealSlot(index: usize, handle: ScrollHandle, input: Rc<InputController>) -> impl IntoElement {
    let bg = if index.is_multiple_of(2) { 0xEDEFF3 } else { 0xE2E5EC };
    let row: Element = if index.is_multiple_of(4) {
        view! {
            <row w="fill" h=SCROLL_VIEW_ROW_HEIGHT fill=bg items="center">
                <Focusable input=input name={STOPS[index / 4]} scrollers={vec![handle]}>
                    <row w="fill" h={SCROLL_VIEW_ROW_HEIGHT - 8.0} fill=SURFACE items="center">
                        <text fs=14 color=INK>
                            {format!("stop {} — Tab reached row {index:02}", index / 4 + 1)}
                        </text>
                    </row>
                </Focusable>
            </row>
        }
        .into_element()
    } else {
        view! {
            <g w="fill" h=SCROLL_VIEW_ROW_HEIGHT fill=bg>
                <text fs=14 color=INK>
                    {format!("row {index:02} — pack my box with five dozen liquor jugs")}
                </text>
            </g>
        }
        .into_element()
    };
    row
}

#[component]
fn RevealContent(handle: ScrollHandle, input: Rc<InputController>) -> impl IntoElement {
    view! {
        <col w="fill" h={SCROLL_VIEW_ROW_COUNT as f32 * SCROLL_VIEW_ROW_HEIGHT}>
            for i in 0..SCROLL_VIEW_ROW_COUNT {
                <RevealSlot index=i handle={handle.clone()} input={input.clone()} />
            }
        </col>
    }
}

/// A viewport whose content holds tab stops. Tabbing past the fold is what exercises the
/// reveal: the stop is measured after layout, then the scroller glides to it.
#[component]
pub fn RevealRow(
    label: &'static str,
    handle: ScrollHandle,
    input: Rc<InputController>,
) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label=label />
            </row>
            <g w="fill" h="fill" clip>
                <scroll
                    axis="y"
                    w="fill"
                    h="fill"
                    handle={handle.clone()}
                    thumb-fill={thumb_ink()}
                >
                    <RevealContent handle=handle input=input />
                </scroll>
            </g>
        </row>
    }
}
