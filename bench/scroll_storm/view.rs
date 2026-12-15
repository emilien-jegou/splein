// Responsibility: The scroll workload's pages — four ways a viewport moves faster than a frame can
// follow, at sizes and speeds no product would ask for.
//!
//! Scrolling is the interaction a framework is judged on, and the one where the difference between
//! *mounted* and *mounted again* is largest: a viewport that moves a thousand pixels a frame mounts an
//! entirely different set of rows every frame, so the per-row cost is paid in full every frame instead
//! of once. The four arms sweep the two axes that decide that cost.
//!
//! - `tide` — one axis, windowed, a stride of a few rows per frame: the shape every list has, driven
//!   hard enough that the window is never still.
//! - `pingpong` — the same page jumping two viewports forward and back on alternating frames, so the
//!   two positions share no row. Content is mounted in both directions, which is the worst case for
//!   anything that prepares ahead of the viewport: preparation for the direction just left is wasted
//!   every other frame.
//! - `grid` — two axes, windowed by cells. A cell window multiplies the mounted set by the column count
//!   and moves in both directions at once.
//! - `flood` — the same rows with no window at all: every row is mounted and laid out, so the reading
//!   is what virtualization is worth rather than what it costs. It is the baseline the other three are
//!   read against, which is why its ladder starts two orders of magnitude below theirs.
//!
//! Every row is a small tree of its own — three nested boxes, a border each, two text runs — because a
//! row that is a single rect lets a batch lane collapse the frame into a handful of draws, and the
//! mounted cost this workload is about would disappear into that collapse.

use riode::dsl::ChildSegment;
use riode::paint::props::stroke;
use riode::prelude::*;
use std::rc::Rc;

pub(crate) const WINDOW_H: f32 = 760.0;
pub(crate) const BG: u32 = 0x0A0C12;
const TEXT_INK: u32 = 0xD6E0F6;
/// Height of one row, in points. Small on purpose: the smaller the row, the more rows a viewport
/// holds, and the mounted set is what this workload is about.
const ROW_H: f32 = 26.0;
/// Side of one grid cell, in points.
const CELL_W: f32 = 64.0;
/// A grid cell is taller than it is wide, so the two axes move at different rates.
const CELL_H: f32 = 96.0;
/// Columns the grid arm carries: sixteen across a 1024-point window.
const GRID_COLS: usize = 16;
/// What the viewport advances per frame in the `tide` arm, in points.
///
/// 240 points is nine rows at 60 Hz: a flick rather than a scroll, so the window never mounts the same
/// row twice in a row.
const TIDE_STEP_PX: f32 = 240.0;
/// How far the `pingpong` arm jumps between two frames: two viewports, so no row survives the jump.
const PINGPONG_JUMP_PX: f32 = 2.0 * WINDOW_H;

/// Logical rows the windowed arms index.
///
/// A logical count, which is the point: two hundred thousand of them cost a viewport's worth of work
/// because a window mounts a viewport's worth of rows.
pub(crate) fn rows() -> usize {
    riode_bench::count_parameter("scroll_rows", 200_000)
}

/// Rows the `flood` arm *mounts*, which is the same axis read the other way.
///
/// Its own knob because its default cannot be the windowed arms': two hundred thousand rows are cheap
/// to index and impossible to mount, so a bare `run scroll_storm.scenario.flood` with a shared default
/// would sit in layout for minutes and report a timeout rather than a frame. Two thousand of these rows
/// is already a frame a laptop notices, and the ladder climbs from two hundred.
pub(crate) fn flood_rows() -> usize {
    riode_bench::count_parameter("scroll_flood_rows", 2_000)
}

/// Cells of overscan on either side of the visible window.
///
/// The knob the virtualization question turns on: overscan is what a viewport pays for smooth motion,
/// and the only part of the mounted set a product states directly.
pub(crate) fn overscan() -> usize {
    riode_bench::count_parameter("scroll_overscan", 8)
}

/// Which page this run draws.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arm {
    Tide,
    PingPong,
    Grid,
    Flood,
}

impl Arm {
    pub(crate) fn of(scenario: &str) -> Self {
        if scenario.ends_with("scenario.pingpong") {
            Self::PingPong
        } else if scenario.ends_with("scenario.grid") {
            Self::Grid
        } else if scenario.ends_with("scenario.flood") {
            Self::Flood
        } else {
            Self::Tide
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Tide => "tide",
            Self::PingPong => "pingpong",
            Self::Grid => "grid",
            Self::Flood => "flood",
        }
    }
}

/// A colour that is a function of the element's identity, so no two rows in a frame agree.
fn hue(id: usize) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a 24-bit colour: the low three bytes of the product are the whole value"
    )]
    let spin = (id as u32).wrapping_mul(2_246_822_519) >> 9;
    0x0E1420 | (spin & 0x00DF_DF)
}

/// One page, at the shape the scenario set.
#[component(name = "scroll_storm::Page")]
pub(crate) fn Page(arm: Arm, rows: usize, flood_rows: usize, overscan: usize) -> impl IntoElement {
    match arm {
        Arm::Tide => tide_page(rows, overscan).into_element(),
        Arm::PingPong => pingpong_page(rows, overscan).into_element(),
        Arm::Grid => grid_page(rows, overscan),
        Arm::Flood => flood_page(flood_rows).into_element(),
    }
}

/// The inside of one row: three nested boxes with a border each, and two text runs at the leaf.
///
/// Deliberately not a single rect. A page of identical rects is a page a batch lane folds into one
/// draw, and the per-row cost this workload exists to measure would be folded with it.
fn row_body(index: usize) -> Element {
    let outer = hue(index);
    let inner = hue(index ^ 0x005A_5A);
    view! {
        <col w="fill" h="fill" fill=inner>
            <row w="fill" h="fill" fill=hue(index ^ 0x000F_0F)>
                <text fs=10.0 color=TEXT_INK>{format!("row {index:06} pack my box with five dozen liquor jugs")}</text>
            </row>
            <row w="fill" h="fill" fill=hue(index ^ 0x0077_77)>
                <text fs=9.0 color=TEXT_INK>{format!("{index:06} · {index:06} · {index:06}")}</text>
            </row>
        </col>
    }
    .into_element()
}

/// One row of a windowed arm: a fixed height, because a track table states it.
#[component(name = "scroll_storm::Row")]
fn Row(index: usize) -> impl IntoElement {
    let outer = hue(index);
    view! { <row w="fill" h=ROW_H fill=outer>{row_body(index)}</row> }
        .prop::<stroke>((1.0, Color::from(outer)))
        .into_element()
}

/// One row of the unwindowed arm, whose height is the measured change rather than a constant.
///
/// A mounted row that never changes costs nothing per frame, and that is not a defect: the compile
/// culls to the viewport, which this arm measured before it was given a change — 2 000 mounted rows
/// reported 92 ops and a 6.6 ms frame. What an unwindowed list costs is *changing*, so the row's own
/// extent is a sawtooth in the frame step and every mounted row has to be laid out again.
#[component(name = "scroll_storm::FloodRow")]
fn FloodRow(index: usize, height: Computed<f32>) -> impl IntoElement {
    let outer = hue(index);
    view! { <row w="fill" h=height fill=outer>{row_body(index)}</row> }
        .prop::<stroke>((1.0, Color::from(outer)))
        .into_element()
}

/// One grid cell: the same shape at a cell's size, so the two-axis arm carries the same per-cell work.
#[component(name = "scroll_storm::Cell")]
fn Cell(index: usize) -> impl IntoElement {
    let tint = hue(index);
    view! {
        <col w="fill" h="fill" fill=tint>
            <text fs=8.0 color=TEXT_INK>{format!("{index:05}")}</text>
        </col>
    }
    .prop::<stroke>((1.0, Color::from(hue(index ^ 0x002C_2C))))
    .into_element()
}

/// A track's extent as the `f32` the layout grammar takes.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
fn extent(value: f64) -> f32 {
    value as f32
}

/// A `u64` count as the `f32` geometry takes, through one named door.
#[expect(
    clippy::cast_precision_loss,
    reason = "the count is a small whole number of points; the geometry pipeline is f32"
)]
fn as_points(value: u64) -> f32 {
    value as f32
}

/// The window of rows both one-axis arms mount, stated once.
///
/// Built inside the segment because that is the only place the viewport can be read: a component body
/// has no node for `scroll_area()` to resolve against, and reading it there turns the row into a panic
/// placeholder the scenario would then be benchmarking.
#[component]
fn WindowedRows(rows: usize, overscan: usize) -> impl IntoElement {
    let marker = scroll_area();
    let track = ScrollTrack::uniform(ROW_H);
    let height = extent(track.total(rows));
    let cells = {
        let track = track.clone();
        ChildSegment::Dynamic(Rc::new(move || {
            let window = ScrollWindow::rows(marker.evaluate(), track.clone())
                .span(0..rows)
                .overscan(overscan);
            window.mounted(|index, _| view! { <Row index=index /> }.into_element())
        }))
    };
    view! { <g w="fill" h=height /> }.child_segments(vec![cells])
}

/// The scroll viewport the one-axis arms share, with the handle the interval drives.
fn one_axis(handle: ScrollHandle, rows: usize, overscan: usize) -> Element {
    view! {
        <col w="fill" h="fill" fill=BG>
            <scroll axis="y" w="fill" h="fill" handle=handle>
                <WindowedRows rows=rows overscan=overscan />
            </scroll>
        </col>
    }
    .into_element()
}

/// One axis, windowed, advanced a fixed stride every frame.
fn tide_page(rows: usize, overscan: usize) -> Element {
    let sc = use_scroll(0.0);
    {
        let sc = sc.clone();
        // A zero period is the shortest interval the ticker takes, which is once per frame — the
        // driver `use_frame_steps` itself uses. A clock-derived step would move on some frames and not
        // others, and the frames it skipped would be sampled as idle.
        use_interval(0.0, move || {
            let max = sc.max().get();
            if max <= 0.0 {
                return;
            }
            let next = sc.offset().get() + TIDE_STEP_PX;
            sc.scroll_to(if next >= max { 0.0 } else { next });
        });
    }
    one_axis(sc, rows, overscan)
}

/// The same window, jumping two viewports forward and back on alternating frames.
///
/// The jump is larger than the viewport so the two positions share no row: every frame mounts a whole
/// set of rows and unmounts the previous one, which is the shape any preparation ahead of the viewport
/// pays for twice as often as it can use.
fn pingpong_page(rows: usize, overscan: usize) -> Element {
    let sc = use_scroll(0.0);
    let phase = use_signal(0u64);
    {
        let sc = sc.clone();
        use_interval(0.0, move || {
            let max = sc.max().get();
            if max <= 0.0 {
                return;
            }
            let step = phase.get().wrapping_add(1);
            phase.set(step);
            let half = as_points(step / 2) * PINGPONG_JUMP_PX;
            let far = if step % 2 == 1 { PINGPONG_JUMP_PX } else { 0.0 };
            sc.scroll_to((half + far) % max);
        });
    }
    one_axis(sc, rows, overscan)
}

/// Two axes, windowed by cells, moving in both directions at once.
fn grid_page(rows: usize, overscan: usize) -> Element {
    let sc = use_scroll(0.0);
    {
        let sc = sc.clone();
        use_interval(0.0, move || {
            for (horizontal, channel) in sc.channels() {
                let max = channel.max.get();
                if max <= 0.0 {
                    continue;
                }
                let step = if horizontal { CELL_W } else { CELL_H };
                let next = channel.offset.get() + step;
                channel.scroll_to(if next >= max { 0.0 } else { next });
            }
        });
    }
    let marker = scroll_area();
    let columns = ScrollTrack::uniform(CELL_W);
    let lines = ScrollTrack::uniform(CELL_H);
    let width = extent(columns.total(GRID_COLS));
    let height = extent(lines.total(rows));
    let cells = {
        let (rows_track, cols_track) = (lines.clone(), columns.clone());
        ChildSegment::Dynamic(Rc::new(move || {
            let window = ScrollWindow::cells(marker.evaluate(), rows_track.clone(), cols_track.clone())
                .spans(0..rows, 0..GRID_COLS)
                .overscan(overscan);
            window.mounted(|row, col| {
                view! { <Cell index={row * GRID_COLS + col} /> }.into_element()
            })
        }))
    };
    let content = view! { <g w=width h=height /> }.child_segments(vec![cells]);
    view! {
        <col w="fill" h="fill" fill=BG>
            <scroll axis="both" w="fill" h="fill" handle=sc>
                {content}
            </scroll>
        </col>
    }
    .into_element()
}

/// No window at all: every row of the list mounted, laid out and painted.
///
/// The arm virtualization is read against. Its cost is the whole list rather than the viewport, so two
/// thousand rows of this shape is already a frame a laptop notices, and the reading that matters is the
/// ratio to `tide` at the same row count.
fn flood_page(rows: usize) -> Element {
    let sc = use_scroll(0.0);
    // One ticker, driving both the scroll and the phase: two zero-period intervals in one component
    // were measured starving each other, so the rows changed on one frame in four and the arm reported
    // a median of nothing. The scroll write is the same write the phase needs, so one callback states
    // both.
    let phase = use_signal(0u64);
    {
        let sc = sc.clone();
        use_interval(0.0, move || {
            phase.update(|phase| *phase = phase.wrapping_add(1));
            let max = sc.max().get();
            if max <= 0.0 {
                return;
            }
            let next = sc.offset().get() + TIDE_STEP_PX;
            sc.scroll_to(if next >= max { 0.0 } else { next });
        });
    }
    let height = extent(ScrollTrack::uniform(ROW_H).total(rows));
    let mut list = group().col().w(Size::fill()).h(height);
    for index in 0..rows {
        // A sawtooth in the frame step, per row: every mounted row changes height on every frame, by
        // enough that the column re-solves rather than absorbing it, so nothing can be reused and the
        // arm's cost is linear in what it mounted. A two-point wobble was measured being quantised
        // away — most frames relaid out nothing at all — which is why the step is a whole row.
        let extent = phase.map(move |phase| ROW_H + as_points((phase + index as u64) % 2) * ROW_H);
        list = list.child(view! { <FloodRow index=index height=extent /> });
    }
    view! {
        <col w="fill" h="fill" fill=BG>
            <scroll axis="y" w="fill" h="fill" handle=sc>
                {list}
            </scroll>
        </col>
    }
    .into_element()
}
