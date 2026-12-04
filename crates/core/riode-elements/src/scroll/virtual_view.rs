// Single responsibility: Windowed row virtualization container with dynamic viewport slice caching.

#![allow(clippy::too_many_arguments)] // Component props intentionally expose virtual-scroll configuration.

use super::clamp::ScrollGesture;
use super::gesture::scroll_viewport_group;
use super::handle::{use_scroll, ScrollHandle, Scrollbar};
use super::report::OnScroll;
use super::frame::{thumb_args, ThumbSpec};
use super::thumb::ThumbArgs;
use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp_install::{install_channel_clamps, ChannelClamps, ChannelSignals};
use super::frame::viewport_frame;
use super::*;
use crate::group::ChildSegment;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Direction, Chain, Size};
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value, HookScope,
};
use riode_core::reactive::Readable;
use riode_core::reactive::{use_signal, Signal};
use riode_macros::component;
use std::cell::Cell;
use std::rc::Rc;

const WINDOW_HYSTERESIS: usize = 4;

/// Advances the window tracker once per tick, before the commit that drains the write.
///
/// The half of the bargain that makes this land in the *same* frame is on the other side: the rows
/// are a `ChildSegment::Dynamic`, so the window read happens inside a builder that the scheduler
/// re-runs when it drains this write, not in a component body, which is only built once a commit.
/// Read a window in a body and the rows arrive a frame late — that was the defect II.18.24 records.
///
/// `is_active` stays false: the tracker never forces redraws on its own; it only reacts when frames
/// already exist (input, gestures, tickers). `advance` always keeps the registration alive.
struct TrackerTicker(Rc<WindowTracker>);

impl riode_core::reactive::ticker::Ticker for TrackerTicker {
    fn advance(&mut self, _dt: f32) -> bool {
        if riode_core::runtime::frame_trace::enabled() {
            let (start, end) = self.0.window.get();
            riode_core::runtime::frame_trace::event(
                "virtual.tracker",
                format_args!(
                    "offset={:.2} current_window={}..{}",
                    self.0.offset.get(),
                    start,
                    end,
                ),
            );
        }
        self.0.resolve();
        true
    }

    fn is_active(&self) -> bool {
        false
    }
}

/// Reproduction-only wheel driver (armed via `RIODE_VIRTUAL_WHEEL_PX`):
/// advances the list's offset every tick, keeping frames coming, exactly as
/// a wheel does — through the same signal the clamp resolve + trackers read.
struct ReproWheel {
    sig: Signal<f32>,
    px: f32,
}

impl riode_core::reactive::ticker::Ticker for ReproWheel {
    fn advance(&mut self, _dt: f32) -> bool {
        let cur = self.sig.get();
        self.sig.set(cur + self.px);
        true
    }

    fn is_active(&self) -> bool {
        true
    }
}

struct WindowTracker {
    direction: Direction,
    offset: Signal<f32>,
    view: ElementRef,
    window: Signal<(usize, usize)>,
    len: usize,
    row_size: f32,
    overscan: usize,
    ticker_generation: Cell<Option<u64>>,
}

impl WindowTracker {
    fn ensure_ticker(self: &Rc<Self>, force: bool) {
        let runtime = self.offset.runtime();
        let generation = runtime.borrow().current_build_gen();
        if !force && self.ticker_generation.get() == generation {
            return;
        }
        self.offset.attach(Box::new(TrackerTicker(Rc::clone(self))));
        self.ticker_generation.set(generation);
    }
}

impl WindowTracker {
    fn resolve(&self) {
        let Some(view) = self.view.rect() else {
            riode_core::runtime::frame_trace::event(
                "virtual.window",
                format_args!("action=skip reason=viewport_unmeasured"),
            );
            return;
        };
        let view_extent = match self.direction {
            Direction::Vertical => view.height,
            Direction::Horizontal => view.width,
        };
        let off = self.offset.get().max(0.0);
        let need_first = (off / self.row_size).floor() as usize;
        let need_last = ((off + view_extent) / self.row_size).ceil() as usize;
        let (cur_s, cur_e) = self.window.get();
        let keep_current = cur_e > cur_s
            && need_first >= cur_s.saturating_add(WINDOW_HYSTERESIS).min(self.len)
            && need_last.saturating_add(WINDOW_HYSTERESIS).min(self.len) <= cur_e;
        if keep_current {
            riode_core::runtime::frame_trace::event(
                "virtual.window",
                format_args!(
                    "action=retain offset={off:.1} viewport={view_extent:.1} row_size={:.1} needed={}..{} current={}..{} requested={}..{}",
                    self.row_size,
                    need_first,
                    need_last,
                    cur_s,
                    cur_e,
                    cur_s,
                    cur_e,
                ),
            );
            return;
        }
        let start = need_first.saturating_sub(self.overscan).min(self.len);
        let end = (need_last + self.overscan).min(self.len).max(start);
        // Diagnostic mode (roadmap-2): rows never leave the window once
        // entered — nothing unmounts, so if a visible row still vanishes the
        // erase is on the paint/damage/raster side, not the window side.
        // Unbounded: dragging deep grows the tree (a jump that mounts tens
        // of thousands of rows will cost one heavy frame — that is the
        // instrument's price, not a regression).
        let (start, end) = if std::env::var_os("RIODE_VIRTUAL_GROW_ONLY").is_some() {
            let cur = self.window.get();
            (start.min(cur.0), end.max(cur.1))
        } else {
            (start, end)
        };
        riode_core::runtime::frame_trace::event(
            "virtual.window",
            format_args!(
                "action=update offset={off:.1} viewport={view_extent:.1} row_size={:.1} needed={}..{} current={}..{} requested={}..{}",
                self.row_size,
                need_first,
                need_last,
                cur_s,
                cur_e,
                start,
                end,
            ),
        );
        self.window.set_if_changed((start, end));
    }
}

fn initial_window(
    direction: Direction,
    size: (Size, Size),
    overscroll: f32,
    row_size: f32,
    len: usize,
) -> (Signal<(usize, usize)>, usize) {
    let (width, height) = size;
    let overscan = ((overscroll / row_size).ceil() as usize).max(2);
    let initial_end = match (direction, width, height) {
        (Direction::Vertical, _, Size::Fixed(h)) => {
            ((h / row_size).ceil() as usize + overscan).min(len)
        }
        (Direction::Horizontal, Size::Fixed(w), _) => {
            ((w / row_size).ceil() as usize + overscan).min(len)
        }
        _ => (overscan * 2).min(len),
    };
    (use_signal((0usize, initial_end)), overscan)
}

struct ScrollState {
    /// Thumb signals, one set per channel. Both are allocated whatever the axis set is, so the hook
    /// order never depends on a prop.
    x: ChannelSignals,
    y: ChannelSignals,
    viewport: ElementRef,
    content: ElementRef,
    axes: ScrollAxes,
    handle: ScrollHandle,
}

impl ScrollState {
    /// The channel the rows window along: the axis set's main axis.
    ///
    /// A virtual list windows *rows* on one axis whatever else it does — `index * row_size` is a
    /// one-dimensional statement — so a two-axis list is "rows windowed, columns panned", which is
    /// exactly a wide table.
    fn rows(&self) -> &ScrollAxisChannel {
        if self.axes.y {
            &self.handle.y
        } else {
            &self.handle.x
        }
    }

    fn row_signals(&self) -> &ChannelSignals {
        if self.axes.y {
            &self.y
        } else {
            &self.x
        }
    }
}

fn scroll_state(
    offset_in: Option<Signal<f32>>,
    handle: Option<ScrollHandle>,
    axes: ScrollAxes,
) -> ScrollState {
    let owned = use_scroll(0.0);
    // One handle carries both channels; a virtual list drives both when it is asked to.
    let mut handle = handle.unwrap_or(owned);
    if let Some(supplied) = offset_in {
        if axes.y {
            handle.y.offset = supplied;
        } else {
            handle.x.offset = supplied;
        }
    }
    let x = ChannelSignals::use_signals();
    let y = ChannelSignals::use_signals();
    let viewport = use_ref();
    handle.publish_viewport(viewport.clone(), axes);
    ScrollState {
        x,
        y,
        viewport,
        content: use_ref(),
        axes,
        handle,
    }
}

/// The two cells a virtual viewport remembers across renders: the drag ladder and the hover flag.
struct GestureCells {
    gesture: Rc<ScrollGesture>,
    hovered: Rc<Cell<bool>>,
}

struct ScrollConfig {
    bounce: bool,
    scrollbar: Scrollbar,
    on_scroll: Option<OnScroll>,
}

fn install_view_clamps(
    scope: &HookScope,
    state: &ScrollState,
    cells: &GestureCells,
    config: ScrollConfig,
) {
    install_channel_clamps(
        scope,
        ChannelClamps {
            axes: state.axes,
            handle: &state.handle,
            x: &state.x,
            y: &state.y,
            bounce: config.bounce,
            viewport: &state.viewport,
            content: &state.content,
            scrollbar: config.scrollbar,
            on_scroll: config.on_scroll,
            hovered: &cells.hovered,
        },
    );
}

#[component]
pub fn VirtualScrollView(
    width: Size,
    height: Size,
    len: usize,
    row_height: f32,
    row: RowFn,
    axis: Option<ScrollAxes>,
    overscroll: Option<f32>,
    offset: Option<Signal<f32>>,
    handle: Option<ScrollHandle>,
    on_scroll: Option<OnScroll>,
    sticky: Option<Element>,
    scrollbar: Option<Scrollbar>,
    thumb_fill: Option<Chain>,
    bounce: Option<bool>,
) -> impl IntoElement {
    let axes = axis.unwrap_or(ScrollAxes::Y);
    // Rows window along the main axis whatever else moves: `index * row_size` is one-dimensional.
    let direction = axes.main();
    let overscroll = overscroll.unwrap_or(DEFAULT_OVERSCROLL);
    let scrollbar = scrollbar.unwrap_or(Scrollbar::Auto);
    let bounce = bounce.unwrap_or(true);
    let row_size = row_height.max(1.0);
    let state = scroll_state(offset, handle, axes);
    let (window, overscan) = initial_window(direction, (width, height), overscroll, row_size, len);
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let cells = GestureCells {
        gesture: memo_cell!(
            scope,
            Rc<ScrollGesture>,
            Rc::new(ScrollGesture::new())
        ),
        hovered: memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false))),
    };
    install_view_clamps(
        &scope,
        &state,
        &cells,
        ScrollConfig {
            bounce,
            scrollbar,
            on_scroll,
        },
    );
    install_tracker(
        &scope,
        TrackerArgs {
            direction,
            offset: state.rows().offset,
            viewport: &state.viewport,
            window,
            len,
            row_size,
            overscan,
        },
    );

    // The rows are a deferred segment, not a value built here: the scheduler re-runs this builder
    // inside the subscriber that read the window, in the commit that drained the window's write, so
    // a jump renders the rows it jumped to in the frame that jumped. Built eagerly in this body the
    // rows would be one frame behind the offset and the viewport would be blank for that frame.
    // A single-axis list fills its cross axis per row; a two-axis one lets each row keep its intrinsic
    // width, which is what gives the horizontal channel something to pan.
    let full_span = !axes.is_both();
    let rows = ChildSegment::Dynamic(Rc::new({
        let row = row.clone();
        move || {
            let (start, end) = window.get();
            build_rows(start, end, direction, row_size, &row, full_span)
        }
    }));
    let total_extent = len as f32 * row_size;
    let thumbs = table_thumbs(state.axes, &state, &cells, thumb_fill, bounce, scrollbar);
    let viewport_children = build_virtual_viewport(VirtualViewport {
        axes,
        x: &state.handle.x,
        y: &state.handle.y,
        content_ref: &state.content,
        rows,
        total_extent,
        sticky,
        thumbs,
    });
    scroll_viewport_group(
        width,
        height,
        state.axes,
        overscroll,
        state.viewport.clone(),
        &state.handle.x,
        &state.handle.y,
        &cells.gesture,
        &cells.hovered,
        &state.viewport,
        state.row_signals().thumb_pos,
        state.row_signals().thumb_size,
        bounce,
        &state.content,
        ScrollSnap::None,
        0.0,
        viewport_children,
    )
}

struct TrackerArgs<'a> {
    direction: Direction,
    offset: Signal<f32>,
    viewport: &'a ElementRef,
    window: Signal<(usize, usize)>,
    len: usize,
    row_size: f32,
    overscan: usize,
}

fn install_tracker(scope: &HookScope, args: TrackerArgs<'_>) {
    let TrackerArgs {
        direction,
        offset,
        viewport,
        window,
        len,
        row_size,
        overscan,
    } = args;
    let slot = next_slot(scope);
    let existing = scope
        .is_stable()
        .then(|| recall_value::<Rc<WindowTracker>>(scope, slot))
        .flatten();
    if let Some(tracker) = existing {
        tracker.ensure_ticker(false);
        return;
    }
    let tracker = Rc::new(WindowTracker {
        direction,
        offset,
        view: viewport.clone(),
        window,
        len,
        row_size,
        overscan,
        ticker_generation: Cell::new(None),
    });
    if scope.is_stable() {
        remember_value(scope, slot, &tracker);
    }
    tracker.ensure_ticker(true);
    if let Some(px) = std::env::var("RIODE_VIRTUAL_WHEEL_PX")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        if px != 0.0 {
            offset.attach(Box::new(ReproWheel { sig: offset, px }));
        }
    }
}

fn build_rows(
    start: usize,
    end: usize,
    direction: Direction,
    row_size: f32,
    row: &RowFn,
    full_span: bool,
) -> Vec<Element> {
    (start..end)
        .map(|i| {
            let build = || {
                let child = (row.0)(i);
                match (direction, full_span) {
                    (Direction::Vertical, true) => view! {
                        <g key={format!("vrow-{i}")} absolute=true w={Size::Percent(1.0)}
                            h={row_size} mt={i as f32 * row_size}>{child}</g>
                    }
                    .into_element(),
                    // Two-axis: the row states no width, so its intrinsic width is what the horizontal
                    // channel pans across. A wide table is exactly this.
                    (Direction::Vertical, false) => view! {
                        <g key={format!("vrow-{i}")} absolute=true
                            h={row_size} mt={i as f32 * row_size}>{child}</g>
                    }
                    .into_element(),
                    (Direction::Horizontal, true) => view! {
                        <g key={format!("vrow-{i}")} absolute=true h={Size::Percent(1.0)}
                            w={row_size} ml={i as f32 * row_size}>{child}</g>
                    }
                    .into_element(),
                    (Direction::Horizontal, false) => view! {
                        <g key={format!("vrow-{i}")} absolute=true
                            w={row_size} ml={i as f32 * row_size}>{child}</g>
                    }
                    .into_element(),
                }
            };
            match riode_core::reactive::Cx::current() {
                Some(cx) => cx.enter_keyed(format!("vrow-{i}"), build),
                None => build(),
            }
        })
        .collect()
}

struct VirtualViewport<'a> {
    axes: ScrollAxes,
    x: &'a ScrollAxisChannel,
    y: &'a ScrollAxisChannel,
    content_ref: &'a ElementRef,
    rows: ChildSegment,
    total_extent: f32,
    sticky: Option<Element>,
    thumbs: Vec<ThumbArgs<'a>>,
}

fn build_virtual_viewport(args: VirtualViewport<'_>) -> Vec<Element> {
    let VirtualViewport {
        axes,
        x,
        y,
        content_ref,
        rows,
        total_extent,
        sticky,
        thumbs,
    } = args;
    let (ox, oy) = (x.offset, y.offset);
    let content_group = match (axes.x, axes.y) {
        (false, true) => view! {
            <col absolute=true isolate_children=true scroll_offset_y={oy}
                w={Size::Percent(1.0)} h={total_extent} bind_ref={content_ref.clone()} />
        },
        (true, false) => view! {
            <row absolute=true isolate_children=true scroll_offset_x={ox}
                h={Size::Percent(1.0)} w={total_extent} bind_ref={content_ref.clone()} />
        },
        // Two-axis: the windowed extent is the rows' total, and the cross extent comes from the rows
        // themselves — so the content group states only the axis it knows.
        (true, true) => view! {
            <col absolute=true isolate_children=true scroll_offset_x={ox} scroll_offset_y={oy}
                h={total_extent} bind_ref={content_ref.clone()} />
        },
        (false, false) => view! {
            <col absolute=true isolate_children=true h={total_extent} bind_ref={content_ref.clone()} />
        },
    };
    viewport_frame(
        content_group.child_segments(vec![rows]).into_element(),
        sticky,
        thumbs,
    )
}

/// One thumb per enabled channel, wired to that channel's motion and published geometry.
fn table_thumbs<'a>(
    axes: ScrollAxes,
    state: &'a ScrollState,
    cells: &'a GestureCells,
    thumb_fill: Option<Chain>,
    bounce: bool,
    scrollbar: Scrollbar,
) -> Vec<ThumbArgs<'a>> {
    if scrollbar == Scrollbar::Hidden {
        return Vec::new();
    }
    let mut thumbs = Vec::new();
    if axes.x {
        thumbs.push(thumb_args(ThumbSpec {
            channel: &state.handle.x,
            signals: &state.x,
            gesture: &cells.gesture,
            hovered: &cells.hovered,
            thumb_fill: thumb_fill.clone(),
            bounce,
        }));
    }
    if axes.y {
        thumbs.push(thumb_args(ThumbSpec {
            channel: &state.handle.y,
            signals: &state.y,
            gesture: &cells.gesture,
            hovered: &cells.hovered,
            thumb_fill,
            bounce,
        }));
    }
    thumbs
}
