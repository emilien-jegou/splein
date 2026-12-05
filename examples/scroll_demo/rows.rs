// Responsibility: Scroll-demo row compositions — clock-driven drift, ScrollView, the virtual list/table, and the selection card.

use riode::prelude::*;
use riode_primitives::props::fill;
use riode::riode_input::FocusableProps;
use std::rc::Rc;

use super::chrome::*;
use super::windowed::*;

pub const TRAVEL: f32 = 160.0;
pub const SCROLL_VIEW_ROW_COUNT: usize = 24;
pub const SCROLL_VIEW_ROW_HEIGHT: f32 = 48.0;
pub const VIRTUAL_ROW_COUNT: usize = 100_000;
pub const VIRTUAL_ROW_HEIGHT: f32 = 36.0;
pub const AUTO_SCROLL_HZ: u32 = 120;
pub const AUTO_SCROLL_STEP_PX: f32 = 2.0;
pub const WIDE_COLS: usize = 14;
pub const WIDE_ROWS: usize = 24;
pub const WIDE_CELL_W: f32 = 160.0;
pub const WIDE_CELL_H: f32 = 64.0;
pub const WIDE_ROW_W: f32 = 1440.0;
pub const WIDE_ROW_COLS: usize = 8;

#[component]
pub fn ScrollRow(label: &'static str, children: Vec<Element>) -> GroupElement {
    view! {
        <row key="virtual-band" w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label={label} />
            </row>
            <g w="fill" h="fill" fill={SURFACE} clip>
                {children}
            </g>
        </row>
    }
}

#[component]
pub fn ScrollViewRow(label: &'static str, handle: ScrollHandle) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label={label} />
            </row>
            <g w="fill" h="fill" clip cursor="grab">
                <ScrollView
                    width="fill"
                    height="fill"
                    handle={handle}
                    thumb_fill={thumb_ink()}
                >
                    <ScrollContent axis="view" />
                </ScrollView>
            </g>
        </row>
    }
}

#[component]
pub fn VirtualScrollRow(
    label: &'static str,
    handle: ScrollHandle,
    logical_rows: usize,
) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label={label} />
            </row>
            <g w="fill" h="fill" clip>
                <ScrollView width="fill" height="fill" handle={handle} thumb_fill={thumb_ink()}>
                    <VirtualList
                        len={logical_rows}
                        track={ScrollTrack::uniform(VIRTUAL_ROW_HEIGHT)}
                        cell={|i, _| view! { <VRow index={i} /> }}
                    />
                </ScrollView>
            </g>
        </row>
    }
}

#[component]
pub fn FocusChip(
    input: Rc<riode::riode_input::InputController>,
    name: &'static str,
    label: &'static str,
    hits: Signal<u32>,
) -> impl IntoElement {
    let on_activate = { Rc::new(move || hits.set(hits.get() + 1)) as Rc<dyn Fn()> };
    view! {
        <Focusable input={input} name={name} on_activate={on_activate}>
            <row w=132 h=44 fill={SURFACE} place="center">
                <text fs=13 color={INK}>{label}</text>
            </row>
        </Focusable>
    }
}

/// A windowed list of wide rows: rows window vertically, columns pan horizontally. This is the
/// two-axis virtual list — `index * row_size` stays one-dimensional, so only the rows window.
#[component]
pub fn VirtualTableRow(label: &'static str, handle: ScrollHandle, logical_rows: usize) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label={label} />
            </row>
            <g w="fill" h="fill" clip>
                <ScrollView
                    width="fill"
                    height="fill"
                    axis={ScrollAxes::BOTH}
                    handle={handle}
                    thumb_fill={thumb_ink()}
                >
                    <VirtualTable
                        len_rows={logical_rows}
                        len_cols={WIDE_ROW_COLS}
                        rows={ScrollTrack::uniform(VIRTUAL_ROW_HEIGHT)}
                        cols={ScrollTrack::uniform(WIDE_ROW_W / WIDE_ROW_COLS as f32)}
                        cell={|r, c| view! { <VTableCell row={r} col={c} /> }}
                    />
                </ScrollView>
            </g>
        </row>
    }
}

/// One sheet cell: the grid asks for a position, so no row has to enumerate the columns.
#[component]
pub fn VTableCell(row: usize, col: usize) -> impl IntoElement {
    let bg = if row.is_multiple_of(2) {
        0xEDEFF3
    } else {
        0xE2E5EC
    };
    view! {
        <col w="fill" h="fill" fill={bg} place="center">
            <text fs=12 color={INK}>{format!("row {row:05} · col {col}")}</text>
        </col>
    }
}

/// A page wider and taller than its viewport: the two-channel case, where one trackpad gesture,
/// one drag, or one wheel event may move both offsets.
#[component]
pub fn TwoAxisRow(label: &'static str, handle: ScrollHandle) -> GroupElement {
    view! {
        <row w="fill" h=110 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label={label} />
            </row>
            <g w="fill" h="fill" clip cursor="grab">
                <ScrollView
                    width="fill"
                    height="fill"
                    axis={ScrollAxes::BOTH}
                    handle={handle}
                    thumb_fill={thumb_ink()}
                >
                    <WideContent />
                </ScrollView>
            </g>
        </row>
    }
}

/// A grid wider and taller than any viewport it is put in, so both channels have range to give.
#[component]
pub fn WideContent() -> impl IntoElement {
    view! {
        <col w={WIDE_COLS as f32 * WIDE_CELL_W} cols="14" gap=0>
            <for i in 0..(WIDE_COLS * WIDE_ROWS)>
                <col
                    w={WIDE_CELL_W}
                    h={WIDE_CELL_H}
                    fill={if i % 2 == 0 { 0xEDEFF3 } else { 0xE2E5EC }}
                    place="center"
                >
                    <text fs=11 color={BODY}>{format!("{}·{}", i / WIDE_COLS, i % WIDE_COLS)}</text>
                </col>
            </for>
        </col>
    }
}

/// Tab-stop strip: Tab/Shift+Tab move focus, Enter/Space activates the focused chip.
#[component]
pub fn FocusRow(input: Rc<riode::riode_input::InputController>) -> impl IntoElement {
    let hits = use_signal(0u32);
    view! {
        <row w="fill" h=132 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label="KEYBOARD" />
            </row>
            <col w="fill" h="fill" p=18 gap=10 fill={SURFACE}>
                <row gap=12 items="center">
                    <FocusChip input={input.clone()} name="chip-a" label="Tab 1" hits={hits.clone()} />
                    <FocusChip input={input.clone()} name="chip-b" label="Tab 2" hits={hits.clone()} />
                    <FocusChip input={input.clone()} name="chip-c" label="Tab 3" hits={hits.clone()} />
                </row>
                <text fs=12 lh=16.0 color={BODY} selectable>
                    "Tab / Shift+Tab move the wash; Enter or Space fires the focused chip."
                </text>
                <text fs=12 lh=16.0 color={INK}>{format!("activations: {}", hits.get())}</text>
            </col>
        </row>
    }
}

#[component]
pub fn VRow(index: usize) -> impl IntoElement {
    let bg = if index.is_multiple_of(2) {
        0xEDEFF3
    } else {
        0xE2E5EC
    };
    let row_label = format!("vrow {index:05} — pack my box with five dozen liquor jugs");
    view! {
        <g w="fill" h=36.0 fill={bg}>
            <text fs=14 color={INK}>{row_label}</text>
        </g>
    }
}

#[component]
pub fn ScrollContent(axis: &'static str) -> impl IntoElement {
    view! {
        <col w=1200.0 h={SCROLL_VIEW_ROW_COUNT as f32 * SCROLL_VIEW_ROW_HEIGHT}>
            <for i in 0..SCROLL_VIEW_ROW_COUNT>
                <g
                    w=1200.0
                    h={SCROLL_VIEW_ROW_HEIGHT}
                    fill={if i % 2 == 0 { 0xEDEFF3 } else { 0xE2E5EC }}
                >
                    <text fs=14 color={INK}>
                        {format!("{axis} · row {i:02} — pack my box with five dozen liquor jugs")}
                    </text>
                </g>
            </for>
        </col>
    }
}

#[component]
pub fn DriftRows(x: Computed<f32>, y: Computed<f32>, xy: Computed<Transform>) -> impl IntoElement {
    view! {
        <col w="fill" gap=16>
            <ScrollRow label="X SCROLL">
                <g absolute scroll_offset_x={x}>
                    <ScrollContent axis="x" />
                </g>
            </ScrollRow>
            <ScrollRow label="Y SCROLL">
                <g absolute scroll_offset_y={y}>
                    <ScrollContent axis="y" />
                </g>
            </ScrollRow>
            <ScrollRow label="X+Y PAINT">
                <g absolute transform={xy}>
                    <ScrollContent axis="xy" />
                </g>
            </ScrollRow>
        </col>
    }
}
