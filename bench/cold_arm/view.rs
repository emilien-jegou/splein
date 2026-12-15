// Responsibility: The cold-arm workload's page — a fixed grid of cards whose paint state either never
// changes, flips once, or advances every frame, so the cost of a new state is separable from the cost
// of the cards.

use riode::prelude::*;
use riode::paint::props::{fill, rounded};

/// Cards on screen when the scenario does not scale them.
const CARDS: usize = 1_500;
const CARD_HEIGHT: f32 = 26.0;

/// Paint states: a fill and the corner radius that goes with it.
///
/// The radius is in here because a corner radius is part of the paint state a renderer keys geometry
/// on: eight palettes with one radius would be eight fills over one pipeline, which is not the churn
/// this probe is about. Eight distinct radii is.
const PALETTES: [(u32, f32); 8] = [
    (0xE2E5EC, 2.0),
    (0xD6DBE6, 5.0),
    (0xC9D0DE, 8.0),
    (0xBCC5D6, 11.0),
    (0xAFBACD, 14.0),
    (0xA2AFC5, 17.0),
    (0x95A4BC, 20.0),
    (0x8899B4, 23.0),
];

const INK: u32 = 0x2A2F3A;

/// How a frame's paint state behaves. The card count, the geometry and the labels are identical
/// across these, so a counter difference is the paint state and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// One palette, forever: the baseline the other two are read against.
    Warm,
    /// Two palettes, alternating twice a second: one new state to pay for, then reuse.
    Swap,
    /// Eight palettes, advancing every frame: a new state every frame, none ever reused.
    Churn,
}

impl Kind {
    /// The kind a scenario's last id segment names, or `Warm` when it names none.
    pub(crate) fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("swap") => Self::Swap,
            Some("churn") => Self::Churn,
            _ => Self::Warm,
        }
    }

    /// The name this kind records as metadata.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Warm => "warm",
            Self::Swap => "swap",
            Self::Churn => "churn",
        }
    }

}

/// Cards this run draws: the scenario's `arm_cards` parameter, or [`CARDS`].
///
/// Read once by `main` and passed down: the card count is held fixed across the three arms, so it is
/// the one input the paint state is allowed to differ by.
pub(crate) fn cards() -> usize {
    riode_bench::count_parameter("arm_cards", CARDS)
}

/// The corner radii the churn arm walks, and the step between them.
///
/// Far more of them than a window has frames, so no two frames of a run can share a churn state —
/// which is what "none is ever reused" has to mean. Keyed round-robin over the eight palettes
/// instead, the run would hold eight states and a cache with room for eight would hit every frame
/// after the first: that measures a lookup, not a state being built.
const CHURN_RADIUS_STEPS: usize = 2048;
const CHURN_RADIUS_MIN: f32 = 2.0;
const CHURN_RADIUS_STEP: f32 = 0.01;

/// The paint state card `index` wears `seconds` into the run: the fill and the radius together,
/// because a radius is part of what a renderer keys geometry on.
///
/// `index` is in here so the churn arm walks the whole state space every frame rather than in
/// lockstep: states alive at once is what a pipeline cache sees in an app whose cards are not
/// identical, and it is the case a per-frame state can actually lose reuse to.
///
/// Every arm but the warm one changes state on every frame, which is what makes the three
/// comparable: on a window of microseconds-long frames a state that flips twice a second changes in
/// a tenth of a percent of them, and a percentile over the window would report the idle frame for
/// both the flip arm and the churn arm. The variable held between swap and churn is therefore
/// reuse — two states versus an unbounded set — and not how often a state changes.
fn paint_state(kind: Kind, steps: u64, index: usize) -> (u32, f32) {
    match kind {
        Kind::Warm => PALETTES[0],
        // The flip arm alternates between the first two palettes, so a cache of two is enough.
        Kind::Swap => PALETTES[usize::from(steps % 2 == 1)],
        Kind::Churn => {
            let slot = usize::try_from(steps)
                .unwrap_or(usize::MAX)
                .wrapping_add(index);
            (
                PALETTES[slot % PALETTES.len()].0,
                CHURN_RADIUS_MIN + (slot % CHURN_RADIUS_STEPS) as f32 * CHURN_RADIUS_STEP,
            )
        }
    }
}

/// The fill a card takes.
///
/// Every arm installs a live read, the warm one included. A static baseline would put *no* per-card
/// binding on the page, so `swap - warm` would contain the price of going live at all — two
/// bindings per card — on top of the price of building a state, and the two cannot be separated
/// afterwards. The controlled variable is how often a state changes, so the binding count is held
/// equal and the warm arm's read always returns the same value.
fn arm_fill(kind: Kind, steps: Signal<u64>, index: usize) -> Prop<Paint> {
    Prop::dynamic(move || Paint::solid(paint_state(kind, steps(), index).0))
}

/// The radius a card takes, by the same rule as [`arm_fill`].
fn arm_radius(kind: Kind, steps: Signal<u64>, index: usize) -> Prop<f32> {
    Prop::dynamic(move || paint_state(kind, steps(), index).1)
}

#[component(name = "cold_arm::Page")]
pub fn Page(kind: Kind, count: usize) -> impl IntoElement {
    // The driver is the frame step: the same sequence in a windowed run and a headless one.
    let steps = use_frame_steps();
    view! {
        <col w="fill" h="fill" gap=2.0 p=12.0>
            for index in 0..count {
                <row w="fill" h=CARD_HEIGHT
                     fill={arm_fill(kind, steps, index)}
                     rounded={arm_radius(kind, steps, index)}>
                    <text color=INK>{format!("card {index:04} — pack my box with five dozen liquor jugs")}</text>
                </row>
            }
        </col>
    }
}
