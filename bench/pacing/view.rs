// Responsibility: The pacing workload's page — a scrolling text column that also changes while the
// window is being resized, so every frame has work in it.

use riode::prelude::*;

/// Paragraphs in the column when the scenario does not scale it. Enough that scrolling repaints
/// under the cursor and a resize has a layout it cannot finish cheaply.
const PARAGRAPHS: usize = 2_000;
const PARAGRAPH_HEIGHT: f32 = 40.0;
/// Pixels the column advances per tick.
///
/// The scrolling exists because a still page is a page a frame can decline to draw: a wake that lands
/// late is only observable on a frame that had something to do. Advancing the same distance every
/// frame is what keeps that true at both rates the sweep compares.
const SCROLL_STEP_PX: f32 = 3.0;

/// Paragraphs this run draws: the scenario's `pacing_paragraphs` parameter, or [`PARAGRAPHS`].
///
/// Read once by the page rather than inside a paragraph, and the one knob a load climb raises —
/// a deadline is only worth measuring on a page that cannot meet it cheaply.
pub(crate) fn paragraphs() -> usize {
    riode_bench::count_parameter("pacing_paragraphs", PARAGRAPHS)
}

/// The page, ticking at the rate the scenario asked for.
///
/// A fixed 60 Hz tick would leave every second frame of the 120 Hz scenarios with nothing changed in
/// it: the scroll would advance at the same pixels per second, but half the measured frames would be
/// idle, which is exactly the shape change `frame.passes` is captured to rule out.
#[component(name = "pacing::Page")]
pub fn Page(pacing_hz: u32, paragraphs: usize) -> impl IntoElement {
    let sc = use_scroll(0.0);
    {
        let sc = sc.clone();
        // Just under one frame period: the timer fires on `elapsed >= period` from a float
        // accumulator, and a period equal to the frame's own delta would land on the wrong side of
        // that comparison whenever the sum rounds down — once every other frame.
        let period = 0.98 / f32::from(u16::try_from(pacing_hz).unwrap_or(60));
        use_interval(period, move || {
            let (offset, max) = (sc.offset().get(), sc.max().get());
            // Wrapping rather than stopping: a column that reached its end would stop doing work, and
            // the second half of a sampled window would measure an idle page.
            sc.scroll_to(if offset >= max { 0.0 } else { offset + SCROLL_STEP_PX });
        });
    }
    view! {
        <scroll axis="y" w="fill" h="fill" handle=sc>
            <col w="fill" h={paragraphs as f32 * PARAGRAPH_HEIGHT} gap=0.0>
                for index in 0..paragraphs {
                    <row w="fill" h=PARAGRAPH_HEIGHT fill={if index.is_multiple_of(2) { 0xE2E5EC } else { 0xEDEFF3 }}>
                        <text color=0x2A2F3A>
                            {format!("paragraph {index:04} — pack my box with five dozen liquor jugs")}
                        </text>
                    </row>
                }
            </col>
        </scroll>
    }
}
