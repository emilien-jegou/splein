// Responsibility: Scroll-demo drag-autoscroll card — a scroller whose text is selectable, wired to the autoscroll extension.

use super::autoscroll::register;
use super::chrome::*;
use riode::prelude::*;

/// Enough lines to overflow the 110 px row several times over, so a drag past the edge has room to
/// crawl and the selection has somewhere to grow.
const LINES: usize = 40;

/// One selectable line. Every line is its own leaf, so a drag sweeping the card is also the
/// cross-node case — one band per line, no gap between them.
#[component]
fn DragLine(index: usize) -> impl IntoElement {
    view! {
        <text
            fs=14
            lh=20.0
            color=INK
            w="fill"
            selectable
            selection-fill={selection_ink()}
            caret-fill={caret_ink()}
        >
            {format!("line {index:02} — hold a drag past the edge and this view keeps crawling")}
        </text>
    }
}

/// A scrolling block of selectable text. The row registers its own handle with the extension so a
/// drag held below the fold scrolls the view instead of standing still.
#[component]
pub fn DragScrollRow(label: &'static str) -> GroupElement {
    let handle = use_scroll(0.0);
    register("drag-scroll", handle.clone());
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
                    <col w="fill">
                        for i in 0..LINES {
                            <DragLine index=i />
                        }
                    </col>
                </scroll>
            </g>
        </row>
    }
}
