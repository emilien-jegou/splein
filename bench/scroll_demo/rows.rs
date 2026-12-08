// Responsibility: Minimal scroll content used only by benchmark scenarios.

use riode::dsl::ChildSegment;
use riode::prelude::*;
use std::rc::Rc;
use riode_primitives::props::fill;

pub(crate) const SCROLL_VIEW_ROW_COUNT: usize = 24;
pub(crate) const SCROLL_VIEW_ROW_HEIGHT: f32 = 48.0;
pub(crate) const VIRTUAL_ROW_COUNT: usize = 100_000;
pub(crate) const VIRTUAL_ROW_HEIGHT: f32 = 36.0;
pub(crate) const AUTO_SCROLL_HZ: u32 = 120;
pub(crate) const AUTO_SCROLL_STEP_PX: f32 = 2.0;

fn scenario() -> String {
    std::env::var("RIODE_BENCH_SCENARIO").unwrap_or_default()
}

fn selected_parameter(name: &str, default: usize) -> usize {
    std::env::var(format!("RIODE_BENCH_PARAM_{}", name.to_ascii_uppercase()))
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or(default)
}

pub(crate) fn is_scrollview_scale() -> bool {
    scenario() == "scroll.scenario.scrollview_scale"
}

pub(crate) fn is_virtual_scroll() -> bool {
    scenario() == "scroll.scenario.virtual_scroll"
}

pub(crate) fn scrollview_row_count() -> usize {
    if is_scrollview_scale() {
        selected_parameter("scrollview_logical_rows", SCROLL_VIEW_ROW_COUNT)
    } else {
        SCROLL_VIEW_ROW_COUNT
    }
}

pub(crate) fn virtual_row_count() -> usize {
    if is_scrollview_scale() {
        VIRTUAL_ROW_COUNT
    } else {
        selected_parameter("virtual_logical_rows", VIRTUAL_ROW_COUNT)
    }
}

#[component]
pub fn LinearScrollWorkload(handle: ScrollHandle, row_count: usize) -> impl IntoElement {
    view! {
        <ScrollView w="fill" h="fill" handle=handle>
            <col w=1200.0 h={row_count as f32 * SCROLL_VIEW_ROW_HEIGHT}>
                <for index in 0..row_count>
                    <LinearScrollRow index=index />
                </for>
            </col>
        </ScrollView>
    }
}

#[component]
pub fn VirtualListWorkload(handle: ScrollHandle, row_count: usize) -> impl IntoElement {
    view! {
        <ScrollView w="fill" h="fill" handle=handle>
            <WindowedRows row_count=row_count />
        </ScrollView>
    }
}

/// The same three lines an app writes: a track table, a window over the published area, a segment.
///
/// The window is built *inside* the segment, because that is the only place the viewport can be read:
/// `scroll_area()` is a marker that resolves during node evaluation, and a component body has no
/// node. Reading it in the body — which this workload used to do — turns the whole row into a panic
/// placeholder, so the scenario would have benchmarked an empty surface. The box states its height
/// from the track table for the same reason: a bounded axis knows its own extent, and only an open one
/// needs a read of the viewport.
#[component]
fn WindowedRows(row_count: usize) -> impl IntoElement {
    let marker = scroll_area();
    let track = ScrollTrack::uniform(VIRTUAL_ROW_HEIGHT);
    let height = extent(track.total(row_count));
    let cells = {
        let track = track.clone();
        ChildSegment::Dynamic(Rc::new(move || {
            let window = ScrollWindow::rows(marker.evaluate(), track.clone()).span(0..row_count);
            window.mounted(|index, _| view! { <VirtualScrollRow index=index /> }.into_element())
        }))
    };
    view! { <g w="fill" h=height /> }.child_segments(vec![cells])
}

/// A track's extent as the `f32` the layout grammar takes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
fn extent(value: f64) -> f32 {
    value as f32
}

#[component(name = "scroll_bench::LinearScrollRow")]
pub fn LinearScrollRow(index: usize) -> impl IntoElement {
    let color = if index.is_multiple_of(2) {
        0xEDEFF3
    } else {
        0xE2E5EC
    };
    view! {
        <row w=1200.0 h=SCROLL_VIEW_ROW_HEIGHT fill=color>
            <text fs=14 color={0x0A0A0A}>
                {format!("row {index:05} — pack my box with five dozen liquor jugs")}
            </text>
        </row>
    }
}

#[component(name = "scroll_bench::VirtualScrollRow")]
pub fn VirtualScrollRow(index: usize) -> impl IntoElement {
    let color = if index.is_multiple_of(2) {
        0xEDEFF3
    } else {
        0xE2E5EC
    };
    view! {
        <row w="fill" h=VIRTUAL_ROW_HEIGHT fill=color>
            <text fs=14 color={0x0A0A0A}>
                {format!("row {index:05} — pack my box with five dozen liquor jugs")}
            </text>
        </row>
    }
}
