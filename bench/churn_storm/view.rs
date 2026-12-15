// Responsibility: The churn workload's pages — three ways the application's state changes faster than
// the frame can present it.
//!
//! Every other workload in the suite changes *something* per frame. These three change everything, and
//! they differ in which resource pays:
//!
//! - `burst` — input arriving faster than frames. The driver queues a burst of pointer samples and
//!   wheel deltas per frame, as a high-rate device does between two presents, and every one of them is
//!   dispatched to a handler on its own: nothing in the pipeline coalesces them. The reading is the
//!   cost per *event*, against `frame.input_events`, and it is the baseline coalescing would be judged
//!   by.
//! - `pulse` — a colour-start with an animation that never stops. Every row of a keyed list is
//!   recoloured from the frame step *and* the list is rotated one place, so each frame produces a
//!   complete new state: nothing can be reused, and the frame cannot be skipped. This is the workload
//!   a latest-state or cancellation policy would be measured against, because every frame it drops is
//!   a frame it had to compute first.
//! - `layers` — isolated layers whose content is static and whose transform is not. Each card carries
//!   `opacity=`, so it opens a layer pair and a composite pass of its own, and its position is a
//!   function of the frame step. Content that did not change but must be composited again is exactly
//!   what late-latched composition and independent composition would separate, so this arm is the
//!   cost those items have to beat.
//!
//! The three are deliberately not combined: an arm that mixed input, reflow and compositing would
//! report one number for three questions.

use riode::prelude::*;

pub(crate) const WINDOW_H: f32 = 760.0;
pub(crate) const BG: u32 = 0x0A0C12;
const TEXT_INK: u32 = 0xD6E0F6;
/// The colour a box takes when the pointer is on it: the visible half of what one event does.
const HOT: u32 = 0xE8503A;

/// Boxes the `burst` arm lays out.
pub(crate) fn boxes() -> usize {
    riode_bench::count_parameter("churn_boxes", 1_200)
}

/// Rows the `pulse` arm rotates.
pub(crate) fn rows() -> usize {
    riode_bench::count_parameter("churn_rows", 1_000)
}

/// Isolated cards the `layers` arm composites.
pub(crate) fn cards() -> usize {
    riode_bench::count_parameter("churn_cards", 96)
}

/// Pointer samples the driver queues per frame.
pub(crate) fn moves() -> usize {
    riode_bench::count_parameter("churn_moves", 24)
}

/// Wheel deltas the driver queues per frame.
pub(crate) fn wheels() -> usize {
    riode_bench::count_parameter("churn_wheels", 8)
}

/// Which page this run draws.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arm {
    Burst,
    Pulse,
    Layers,
}

impl Arm {
    pub(crate) fn of(scenario: &str) -> Self {
        if scenario.ends_with("scenario.pulse") {
            Self::Pulse
        } else if scenario.ends_with("scenario.layers") {
            Self::Layers
        } else {
            Self::Burst
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Burst => "burst",
            Self::Pulse => "pulse",
            Self::Layers => "layers",
        }
    }
}

/// A colour that is a function of the element's identity, so no two elements in a frame agree.
fn hue(id: usize) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a 24-bit colour: the low three bytes of the product are the whole value"
    )]
    let spin = (id as u32).wrapping_mul(2_654_435_761) >> 8;
    0x101822 | (spin & 0x00DF_DF)
}

/// A `u64` count as the `f32` geometry takes, through one named door.
#[expect(
    clippy::cast_precision_loss,
    reason = "the count is a small whole number of points; the geometry pipeline is f32"
)]
fn as_points(value: u64) -> f32 {
    value as f32
}

/// One page, at the shape the scenario set.
#[component(name = "churn_storm::Page")]
pub(crate) fn Page(arm: Arm, boxes: usize, rows: usize, cards: usize) -> impl IntoElement {
    match arm {
        Arm::Burst => burst_page(boxes).into_element(),
        Arm::Pulse => pulse_page(rows).into_element(),
        Arm::Layers => layers_page(cards).into_element(),
    }
}

/// Columns the `burst` grid lays out. Fixed, so the ladder moves the box count and not the geometry.
const BURST_COLS: usize = 32;
const BURST_SIDE: f32 = 30.0;

/// One box of the input grid, and the two things an event does to it.
///
/// The handler writes a signal that changes both the fill and the box's own margin: a write that only
/// changed paint would let the frame skip layout, and the point of the arm is what a burst of events
/// costs the frame rather than what it costs the painter.
#[component(name = "churn_storm::BurstBox")]
fn BurstBox(index: usize) -> impl IntoElement {
    let hot = use_signal(false);
    let tint = hue(index);
    let lit = Prop::Static(Paint::solid(tint)).when(hot, Paint::solid(HOT));
    let pressed = hot.clone();
    let released = hot;
    view! {
        <col w=BURST_SIDE h=BURST_SIDE fill=lit ml=0.0>
            <text fs=8.0 color=TEXT_INK>{format!("{index:04}")}</text>
        </col>
    }
    .on_pointer_move(move |_| pressed.set(true))
    .on_pointer_leave(move |_| released.set(false))
    .into_element()
}

/// Input arriving faster than frames: a grid of boxes, every one of them listening for the pointer.
fn burst_page(boxes: usize) -> Element {
    let grid_rows = boxes.div_ceil(BURST_COLS);
    let height = as_points(u64::try_from(grid_rows).unwrap_or(u64::MAX)) * BURST_SIDE;
    let mut grid = group().col().w(Size::fill()).h(height).p(0.0).gap(0.0);
    for line in 0..grid_rows {
        let mut row = group().row().w(Size::fill()).h(BURST_SIDE).gap(0.0);
        for col in 0..BURST_COLS {
            let index = line * BURST_COLS + col;
            if index < boxes {
                row = row.child(view! { <BurstBox index=index /> });
            }
        }
        grid = grid.child(row);
    }
    let content = view! { <g w="fill" h=height /> }.child(grid);
    view! {
        <col w="fill" h="fill" fill=BG>
            <scroll axis="y" w="fill" h="fill">
                {content}
            </scroll>
        </col>
    }
    .into_element()
}

/// One row of the rotating list: identity, colour, label.
#[derive(Clone, PartialEq)]
struct Row {
    id: usize,
    colour: u32,
    label: String,
}

/// The list at one frame, rotated one place, with every colour shifted by the frame itself.
///
/// Both halves matter: the rotation makes reconciliation move every child, and the recolour makes paint
/// change for every child, so no part of the frame can be reused from the last one.
fn rows_at(count: usize, steps: u64) -> Vec<Row> {
    let shift = usize::try_from(steps % count.max(1) as u64).unwrap_or(0);
    (0..count)
        .map(|slot| {
            let id = (slot + count - shift) % count;
            Row {
                id,
                colour: hue(id ^ usize::try_from(steps % 64).unwrap_or(0)),
                label: format!("{id:05} churn · {id:05} · five dozen liquor jugs"),
            }
        })
        .collect()
}

/// A colour-start that never settles: every row recoloured and reordered on every frame.
fn pulse_page(count: usize) -> Element {
    let steps = use_frame_steps();
    let items = steps.map(move |steps| rows_at(count, steps));
    view! {
        <col w="fill" h="fill" fill=BG>
            for (_index, row) in items key={.id} {
                <row w="fill" h=24.0 fill=row.colour>
                    <text fs=10.0 color=TEXT_INK>{row.label}</text>
                </row>
            }
        </col>
    }
    .into_element()
}

const CARD_W: f32 = 260.0;
const CARD_H: f32 = 160.0;

/// The content of one card: a small static tree that never changes, so the arm measures compositing.
///
/// Eight boxes and two runs of text, none of them reactive. If a frame of this arm is expensive, it is
/// expensive for the layer it opened rather than for the content it rebuilt — and that distinction is
/// the whole reading.
fn card_content(seed: usize) -> Element {
    let mut stack = group().col().w(Size::fill()).h(Size::fill()).p(2.0).gap(0.0);
    for level in 0..8 {
        stack = stack.child(
            view! {
                <row w="fill" h="fill" fill=hue(seed + level)>
                    <text fs=8.0 color=TEXT_INK>{format!("card {seed:03} line {level}")}</text>
                </row>
            }
            .into_element(),
        );
    }
    stack.into_element()
}

/// Isolated layers: static content, moving transform, and a composite pass each.
///
/// `opacity=` is what opens a layer: any non-empty composite state isolates the subtree, whatever the
/// value, so `opacity=0.62` and `opacity=1.0` cost the same. The position is a function of the frame
/// step, so each frame is a new composition of content that did not change.
fn layers_page(cards: usize) -> Element {
    let steps = use_frame_steps();
    let mut stack = group().w(Size::fill()).h(Size::fill());
    for index in 0..cards {
        let left = steps.map(move |steps| {
            as_points((steps.wrapping_mul(7) + index as u64) % 30) * 12.0
        });
        let top = steps.map(move |steps| {
            let span = u64::try_from((WINDOW_H as usize).saturating_sub(CARD_H as usize)).unwrap_or(1);
            as_points((steps.wrapping_mul(5) + index as u64) % span.max(1))
        });
        stack = stack.child(
            view! {
                <g absolute=true ml=left mt=top w=CARD_W h=CARD_H opacity=0.62>
                    {card_content(index)}
                </g>
            }
            .into_element(),
        );
    }
    view! { <col w="fill" h="fill" fill=BG>{stack}</col> }.into_element()
}
