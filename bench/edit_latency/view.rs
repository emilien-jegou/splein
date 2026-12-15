// Responsibility: The edit-latency workload's page — one edited text run above a large static tree,
// with the edit's position in the run selected by the scenario.

use riode::prelude::*;

/// Rows below the editor when the scenario does not scale them.
///
/// The tree exists to be *unchanged*: a keystroke that repaginates it is the failure this probe is
/// built to catch, and a small tree would hide that in the cost of the edit itself.
const ROWS: usize = 20_000;
const ROW_HEIGHT: f32 = 26.0;
/// Height of the editor card. Fixed, so the block below it never moves because its own text grew.
const CARD_HEIGHT: f32 = 260.0;
/// The typed corpus. ASCII only, deliberately: the body is cut at byte offsets, and a multibyte
/// character would make a step land mid-character and panic.
///
/// Its length is the body's maximum, computed rather than written down: a bound one character past
/// the end of this literal panics inside the measured window, which is a run that never finishes.
const CORPUS: &str = concat!(
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
    "Pack my box with five dozen liquor jugs, then ship it to the docks. ",
);
/// The fixed end of the body: the head the tail arm appends behind, and the tail the head arm
/// inserts in front of.
const ANCHOR: &str = "draft: ";

const INK: u32 = 0x2A2F3A;
const CARD_FILL: u32 = 0xF7F8FA;
/// The colour the control arm alternates the card to. It is not decoration: the control page has to do
/// *some* work every frame, or idle frames would be compared against edited ones and the whole
/// per-edit cost would be attributed to the edit. Alternating every frame is that requirement, not a
/// visual flourish.
const CARD_FILL_ALT: u32 = 0xEFF1F6;
const ROW_EVEN: u32 = 0xE2E5EC;
const ROW_ODD: u32 = 0xEDEFF3;

/// Where a frame's edit lands. The tree, the edit rate and the edited run are the same across these,
/// so the counters differ only by how much of the run the edit invalidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Append at the end: the last line grows, everything before it keeps its break.
    Tail,
    /// Insert at the front: the first break moves, so the whole run re-flows.
    Head,
    /// No edit at all: a constant body, and the card's own fill alternating instead, so the frame is
    /// as busy as the other two without any text work in it.
    Control,
}

impl Kind {
    /// The kind a scenario's last id segment names, or `Control` when it names none.
    pub(crate) fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("type_tail") => Self::Tail,
            Some("type_head") => Self::Head,
            _ => Self::Control,
        }
    }

    /// The name this kind records as metadata.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Tail => "type_tail",
            Self::Head => "type_head",
            Self::Control => "control",
        }
    }
}

/// Rows this run walks: the scenario's `edit_rows` parameter, or [`ROWS`].
///
/// Read once by `main` and passed down: the unchanged tree is the thing the probe holds fixed, so
/// its size belongs to the scenario, not to a lookup inside the page.
pub(crate) fn rows() -> usize {
    riode_bench::count_parameter("edit_rows", ROWS)
}

#[component(name = "edit_latency::Page")]
pub fn Page(kind: Kind, count: usize) -> impl IntoElement {
    // The driver is the frame step: one edit per frame, the same sequence in a windowed run and a
    // headless one, and no extension has to synthesize input. A clock-derived step would edit once
    // per sixtieth of a second, which on an uncapped window is one frame in thirty.
    let body = use_frame_steps().map(move |steps| {
        let steps = usize::try_from(steps).unwrap_or(usize::MAX);
        // A character a frame out to the end of the corpus and back again. A sawtooth would drop the
        // whole run once per cycle, and that reset — the largest edit the run could make — would
        // land inside the sampled window and be averaged into "the cost of one keystroke".
        let held = CORPUS.len();
        let phase = steps % (held * 2);
        let step = if phase <= held { phase } else { held * 2 - phase };
        // Cutting on a byte offset is safe because the corpus is ASCII (see `CORPUS`).
        let taken = &CORPUS[..step];
        match kind {
            Kind::Tail => format!("{ANCHOR}{taken}"),
            Kind::Head => format!("{taken}{ANCHOR}"),
            Kind::Control => ANCHOR.to_string(),
        }
    });

    // The control arm's paint work: one fill change per frame, on the card and nowhere else. Keyed
    // on the frame step rather than on a fraction of a second — at two changes a second, most frames
    // would change nothing, and an idle baseline charges every idle frame to the edit.
    let card_fill = use_frame_steps().map(move |steps| {
        let alternate = steps % 2 == 1;
        Paint::solid(match kind {
            Kind::Control if alternate => CARD_FILL_ALT,
            _ => CARD_FILL,
        })
    });

    view! {
        <col w="fill" h="fill" gap=0.0>
            <row w="fill" h=CARD_HEIGHT fill=card_fill>
                <col w="fill" h="fill" p=16.0 gap=8.0>
                    <text color=INK>{body}</text>
                </col>
            </row>
            for index in 0..count {
                <row w="fill" h=ROW_HEIGHT fill={if index.is_multiple_of(2) { ROW_EVEN } else { ROW_ODD }}>
                    <text color=INK>{format!("row {index:05} — pack my box with five dozen liquor jugs")}</text>
                </row>
            }
        </col>
    }
}
