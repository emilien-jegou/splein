// Responsibility: Scroll-demo page assembly, clock drivers, auto-scroll interval, and root shell layout.

use super::chrome::*;
use super::dialog::*;
use super::drag_rows::*;
use super::reveal::*;
use super::rows::*;
use super::selection::*;
use super::tiles::*;
use riode::prelude::*;
use riode::riode_primitives::input::use_input;

/// Seconds for one full sweep of the page's translation.
const PERIOD_SECS: f64 = 16.0;

/// The triangle wave the page rides, as the `f32` the transform is built in.
///
/// The clock is `f64`; this is the one narrowing into the layout's precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the transform pipeline is `f32` and this is the one door into it"
)]
fn triangle(secs: f64) -> f32 {
    let phase = (secs % PERIOD_SECS) / PERIOD_SECS;
    let tri = if phase < 0.5 {
        phase * 2.0
    } else {
        2.0 - phase * 2.0
    };
    tri as f32
}

#[component(name = "scroll_demo::Page")]
pub fn Page() -> impl IntoElement {
    let clock = use_frame_clock();
    let t = clock.map(triangle);

    let x = t.clone().map(|v| v * TRAVEL);
    let y = t.clone().map(|v| v * TRAVEL);
    let xy = t.map(|v| Transform::from_translation(-v * TRAVEL, -v * TRAVEL));

    let sc = use_scroll(0.0);
    let dir = use_signal(1.0f32);
    {
        let sc = sc.clone();
        use_interval(1.0 / AUTO_SCROLL_HZ as f32, move || {
            let (cur, max) = (sc.offset().get(), sc.max().get());
            if cur >= max {
                dir.set(-1.0);
            } else if cur <= 0.0 {
                dir.set(1.0);
            }
            sc.scroll_by(dir.get() * AUTO_SCROLL_STEP_PX);
        });
    }

    // The input layer: one controller at the root, one key handler on the root element, and
    // every `Focusable` below registers into it.
    let input = use_input();
    let vsc = use_scroll(0.0);
    let rsc = use_scroll(0.0);
    let bsc = use_scroll(0.0);
    let tsc = use_scroll(0.0);
    let casc = use_scroll(0.0);
    // The keymap is data: two app bindings on top of the defaults (Tab, Shift+Tab, Enter, Space).
    // The sequence spelling is whitespace-separated, and the pending prefix holds for 400 ms.
    {
        let top = rsc.clone();
        input
            .bind("Primary+Home", "reveal-top", move || top.scroll_to(0.0))
            .expect("the literal Primary+Home spelling");
        let bottom = rsc.clone();
        input
            .bind("Primary+K Primary+C", "reveal-end", move || {
                bottom.scroll_to(bottom.max().get())
            })
            .expect("the literal two-chord spelling");
    }
    let virtual_rows = VIRTUAL_ROW_COUNT;
    let copy = "Rows 1-3 drift at ~20px/s. Row 4 auto-scrolls a 24-row ScrollView; row 6 is a manually-driven virtual list over a published ScrollArea (wheel, drag, thumb, keys). The BOTH AXES pane is a 14x24 grid wider and taller than its viewport: a two-finger pan, a diagonal drag and both wheel deltas move both offsets at once, with a bar on each edge. VIRTUAL TABLE is the same thing on two axes: 100 000 rows of eight columns, both windowed — the grid asks for a position and gets a cell, so no row enumerates its columns. Row 5 is six tab stops spread through a ScrollView: Tab glides each into view, Cmd/Ctrl+Home jumps back to the top, and Cmd/Ctrl+K then C jumps to the end (a two-chord sequence). TILE CANVAS is a two-axis canvas whose coordinates go negative: coordinate 0 sits two tiles in from the box corner, so panning across the seam crosses zero with no re-layout and no resize of the content box. The SELECTION card is selectable text: drag for the band, double-click for a word, triple for a paragraph, quadruple for the whole document (as does Cmd/Ctrl+A). Ctrl+C copies, Ctrl+X cuts (Ctrl+Insert and Shift+Insert are the Windows spellings), and a drag that starts inside a band moves the text. Anything selected is also on PRIMARY, so middle-click pastes it. The caret blinks 530 ms on, 530 ms off, and restarts on every keystroke.";

    view! {
        <g w="fill" h="fill" on:key={input.key_handler()}>
            <Shell
                eyebrow-label="SCROLL · THUMB · SELECTION"
                title="Scroll channel drift, scrollbar thumb paint, live text selection."
                copy=copy
            >
                <col w="fill" h="fill" gap=16>
                    <DriftRows x=x y=y xy=xy />
                    <FocusRow input={input.clone()} />
                    <DialogRow input={input.clone()} />
                    <ScrollViewRow label="SCROLLVIEW" handle=sc />
                    <RevealRow label="TAB REVEAL" handle=rsc input={input.clone()} />
                    <VirtualScrollRow label="VIRTUAL LIST" handle=vsc logical-rows=virtual_rows />
                    <TwoAxisRow label="BOTH AXES" handle=bsc />
                    <VirtualTableRow label="VIRTUAL TABLE" handle=tsc logical-rows=virtual_rows />
                    <TileCanvasRow label="TILE CANVAS" handle=casc />
                    <SelectionRow label="SELECTION" input={input.clone()} />
                    <DragScrollRow label="DRAG SCROLL" />
                </col>
            </Shell>
        </g>
    }
}
