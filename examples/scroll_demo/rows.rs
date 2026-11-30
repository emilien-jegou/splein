// Responsibility: Scroll-demo row compositions — clock-driven drift, ScrollView, VirtualScrollView, and selection card.

use riode::prelude::*;
use riode_primitives::props::fill;
use riode::riode_input::FocusableProps;
use std::rc::Rc;

use super::chrome::*;
use super::live_text::*;

pub const TRAVEL: f32 = 160.0;
pub const SCROLL_VIEW_ROW_COUNT: usize = 24;
pub const SCROLL_VIEW_ROW_HEIGHT: f32 = 48.0;
pub const VIRTUAL_ROW_COUNT: usize = 100_000;
pub const VIRTUAL_ROW_HEIGHT: f32 = 36.0;
pub const AUTO_SCROLL_HZ: u32 = 120;
pub const AUTO_SCROLL_STEP_PX: f32 = 2.0;

#[component]
pub fn ScrollRow(label: &'static str, children: Vec<Element>) -> GroupElement {
    view! {
        <g row w="fill" h=110 align="center" gap=16>
            <g w=96 h="fill" align="center">
                <Eyebrow label={label} />
            </g>
            <g w="fill" h="fill" fill={SURFACE} clip>
                {children}
            </g>
        </g>
    }
}

#[component]
pub fn ScrollViewRow(label: &'static str, handle: ScrollHandle) -> GroupElement {
    view! {
        <g row w="fill" h=110 align="center" gap=16>
            <g w=96 h="fill" align="center">
                <Eyebrow label={label} />
            </g>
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
        </g>
    }
}

#[component]
pub fn VirtualScrollRow(
    label: &'static str,
    handle: ScrollHandle,
    logical_rows: usize,
) -> GroupElement {
    view! {
        <g row w="fill" h=110 align="center" gap=16>
            <g w=96 h="fill" align="center">
                <Eyebrow label={label} />
            </g>
            <g w="fill" h="fill" clip>
                <VirtualScrollView
                    width="fill"
                    height="fill"
                    len={logical_rows}
                    row_height={VIRTUAL_ROW_HEIGHT}
                    handle={handle}
                    thumb_fill={thumb_ink()}
                    row={|i| view! { <VRow index={i} /> }}
                />
            </g>
        </g>
    }
}

#[component]
pub fn SelectionRow(label: &'static str, input: Rc<riode::riode_input::InputController>) -> impl IntoElement {
    // Reading the window-focus signal here subscribes the card, so losing focus re-renders it with
    // the receded band instead of leaving a focused-looking selection in a background window.
    let active = input.window_active();
    view! {
        <g row w="fill" h=240 align="center" gap=16>
            <g w=96 h="fill" align="center">
                <Eyebrow label={label} />
            </g>
            <g col w="fill" h="fill" p=18 gap=6 fill={SURFACE}>
                <SelectionLine text="Drag across these lines — one highlight band per line, behind the glyphs." band={active} />
                <SelectionLine text="Double-click a word for a whole-word grab; hold and sweep across nodes." band={active} />
                <SelectionLine text="Release keeps the band; Ctrl+C reaches the OS clipboard; one click clears." band={active} />
                <SelectionLine text="Text without a selection_fill highlight stays selectable and paints nothing." band={active} />
                <EditableLine />
                <CappedField />
                <LiveAppendLine />
                <RemountLine />
            </g>
        </g>
    }
}

/// An editable run: the leaf owns the caret and the text, the app mirrors it back through
/// `on_input`. Click to place the caret, type, Backspace/Delete, Enter for a new line.
#[component]
pub fn EditableLine() -> impl IntoElement {
    let value = use_signal(String::from("Editable — click and type; the app mirrors every keystroke."));
    let sink = value;
    let on_input = move |next: &str| sink.set(next.to_string());
    view! {
        <text
            s=14
            lh=20.0
            color={INK}
            w="fill"
            editable
            caret_fill={caret_ink()}
            on_input={on_input}
        >{value.get()}</text>
    }
}

/// A single-line field: no soft wrap, `Enter` does nothing, and the run stops at 24 characters.
#[component]
pub fn CappedField() -> impl IntoElement {
    let value = use_signal(String::from("single_line · max_chars=24"));
    let sink = value;
    let on_input = move |next: &str| sink.set(next.to_string());
    let used = value.get().chars().count();
    view! {
        <g row h=44 align="center" gap=10>
            <g w="fill" h=30 fill={SURFACE} align="center" p=6>
                <text
                    s=14
                    lh=20.0
                    color={INK}
                    w="fill"
                    editable
                    single_line
                    max_chars=24
                    caret_fill={caret_ink()}
                    on_input={on_input}
                >{value.get()}</text>
            </g>
            <text s=12 color={INK}>{format!("{used}/24")}</text>
        </g>
    }
}

#[component]
pub fn SelectionLine(text: &'static str, band: bool) -> impl IntoElement {
    view! {
        <text
            s=14
            lh=20.0
            color={INK}
            w="fill"
            selectable
            selection_fill={selection_ink_active(band)}
            caret_fill={caret_ink()}
        >{text}</text>
    }
}

/// One keyboard-reachable chip: the wrapper owns the tab stop, the label shows activations.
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
            <g w=132 h=44 fill={SURFACE} align="center">
                <text s=13 color={INK}>{label}</text>
            </g>
        </Focusable>
    }
}

/// Tab-stop strip: Tab/Shift+Tab move focus, Enter/Space activates the focused chip.
#[component]
pub fn FocusRow(input: Rc<riode::riode_input::InputController>) -> impl IntoElement {
    let hits = use_signal(0u32);
    view! {
        <g row w="fill" h=132 align="center" gap=16>
            <g w=96 h="fill" align="center">
                <Eyebrow label="KEYBOARD" />
            </g>
            <g col w="fill" h="fill" p=18 gap=10 fill={SURFACE}>
                <g row gap=12 align_v="center">
                    <FocusChip input={input.clone()} name="chip-a" label="Tab 1" hits={hits.clone()} />
                    <FocusChip input={input.clone()} name="chip-b" label="Tab 2" hits={hits.clone()} />
                    <FocusChip input={input.clone()} name="chip-c" label="Tab 3" hits={hits.clone()} />
                </g>
                <text s=12 lh=16.0 color={BODY} selectable>
                    "Tab / Shift+Tab move the wash; Enter or Space fires the focused chip."
                </text>
                <text s=12 lh=16.0 color={INK}>{format!("activations: {}", hits.get())}</text>
            </g>
        </g>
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
            <text s=14 color={INK}>{row_label}</text>
        </g>
    }
}

#[component]
pub fn ScrollContent(axis: &'static str) -> impl IntoElement {
    view! {
        <g col w=1200.0 h={SCROLL_VIEW_ROW_COUNT as f32 * SCROLL_VIEW_ROW_HEIGHT}>
            <for i in 0..SCROLL_VIEW_ROW_COUNT>
                <g
                    w=1200.0
                    h={SCROLL_VIEW_ROW_HEIGHT}
                    fill={if i % 2 == 0 { 0xEDEFF3 } else { 0xE2E5EC }}
                >
                    <text s=14 color={INK}>
                        {format!("{axis} · row {i:02} — pack my box with five dozen liquor jugs")}
                    </text>
                </g>
            </for>
        </g>
    }
}

#[component]
pub fn DriftRows(x: Computed<f32>, y: Computed<f32>, xy: Computed<Transform>) -> impl IntoElement {
    view! {
        <g col w="fill" gap=16>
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
        </g>
    }
}
