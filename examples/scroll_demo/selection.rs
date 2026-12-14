// Responsibility: The SELECTION card — selectable runs, the editable and single-line fields, and the inline paragraph.

use riode::prelude::*;
use riode::riode_primitives::input::InputController;
use std::rc::Rc;

use super::chrome::*;
use super::live_text::*;

#[component]
pub fn SelectionRow(label: &'static str, input: Rc<InputController>) -> impl IntoElement {
    // Reading the window-focus signal here subscribes the card, so losing focus re-renders it with
    // the receded band instead of leaving a focused-looking selection in a background window.
    let active = input.window_active();
    view! {
        <row w="fill" h=240 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label=label />
            </row>
            <col w="fill" h="fill" p=18 gap=6 fill=SURFACE>
                <SelectionLine text="Drag across these lines — one highlight band per line, behind the glyphs." band=active />
                <SelectionLine text="Double-click a word for a whole-word grab; hold and sweep across nodes." band=active />
                <SelectionLine text="Release keeps the band; Ctrl+C reaches the OS clipboard; one click clears." band=active />
                <DefaultBandLine />
                <EditableLine />
                <CappedField />
                <LiveAppendLine />
                <RemountLine />
                <InlineParagraph band=active />
            </col>
        </row>
    }
}

/// One paragraph built from three styled runs, so the copy separator is checkable by hand.
///
/// Select across all three and copy: the text arrives as one line, because each run declares itself
/// an inline continuation. Select the paragraph plus the line above it instead and the block boundary
/// between them contributes exactly one line break — and none at the end.
#[component]
pub fn InlineParagraph(band: bool) -> impl IntoElement {
    let run = |content: &'static str, ink: u32| {
        text(content)
            .fs(14)
            .lh(20.0)
            .color(ink)
            .inline(true)
            .selectable(true)
            .selection_fill(selection_ink_active(band))
            .into_element()
    };
    view! {
        <row w="fill" h=20.0 place="center">
            {run("inline runs ", INK)}
            {run("copy as one ", MUTED)}
            {run("line, not three.", INK)}
        </row>
    }
}

/// An editable run: the leaf owns the caret and the text, the app mirrors it back through
/// `on_input`. Click to place the caret, type, Backspace/Delete, Enter for a new line.
#[component]
pub fn EditableLine() -> impl IntoElement {
    let value = use_signal(String::from("Editable — click and type; the app mirrors every keystroke."));
    let sink = value;
    let on_input = move |info: &InputInfo| sink.set(info.text.clone());
    view! {
        <text
            fs=14
            lh=20.0
            color=INK
            w="fill"
            editable
            caret-fill={caret_ink()}
            on:input=on_input
        >{value}</text>
    }
}

/// A single-line field: no soft wrap, `Enter` does nothing, and the run stops at 24 characters.
#[component]
pub fn CappedField() -> impl IntoElement {
    let value = use_signal(String::from("single-line · max-chars=24"));
    let sink = value;
    let on_input = move |info: &InputInfo| sink.set(info.text.clone());
    // A derivation, not a count read once: the counter has to follow the field.
    let used = value.map(|text| text.chars().count());
    view! {
        <row h=44 place="center" gap=10>
            <row w="fill" h=30 fill=SURFACE place="center" p=6>
                <text
                    fs=14
                    lh=20.0
                    color=INK
                    w="fill"
                    editable
                    single-line
                    max-chars=24
                    caret-fill={caret_ink()}
                    on:input=on_input
                >{value}</text>
            </row>
            <text fs=12 color=INK>{used.map(|n| format!("{n}/24"))}</text>
        </row>
    }
}

#[component]
pub fn SelectionLine(text: &'static str, band: bool) -> impl IntoElement {
    view! {
        <text
            fs=14
            lh=20.0
            color=INK
            w="fill"
            selectable
            selection-fill={selection_ink_active(band)}
            caret-fill={caret_ink()}
        >{text}</text>
    }
}

/// A selectable run with no material at all.
///
/// It paints the engine's own band — a 30 % blue — because a selection nobody can see is worse than a
/// selection in the wrong colour. Supplying `selection_fill` is how an app says what colour it wants,
/// not how it makes a selection visible in the first place.
#[component]
pub fn DefaultBandLine() -> impl IntoElement {
    view! {
        <text fs=14 lh=20.0 color=INK w="fill" selectable>
            "No selection_fill anywhere: the engine's default band, which is why this line highlights at all."
        </text>
    }
}
