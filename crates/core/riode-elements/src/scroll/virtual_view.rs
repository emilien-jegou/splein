// Single responsibility: Windowed row virtualization container with dynamic viewport slice caching.

use riode_core::reactive::Readable;
use super::clamp::{ScrollClamp, ScrollGesture};
use super::gesture::{scroll_thumb, scroll_viewport_group};
use super::*;
use riode_core::dsl::IntoElement;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::flip::use_ref;
use crate::group::group;
use riode_core::foundation::{Direction, Margin, Material, Size};
use riode_macros::component;
use riode_core::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use riode_core::reactive::{use_signal, Signal};
use std::cell::Cell;
use std::rc::Rc;

const WINDOW_HYSTERESIS: usize = 4;

/// Advances the window tracker once per tick. Runs during the react pass —
/// before the drain — so a row window rebuilt here reconciles in the very
/// same frame. `is_active` stays false: the tracker never forces redraws on
/// its own; it only reacts when frames already exist (input, gestures,
/// tickers). `advance` always keeps the registration alive.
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
        self.offset
            .attach(Box::new(TrackerTicker(Rc::clone(self))));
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

#[component]
pub fn VirtualScrollView(
    width: Size,
    height: Size,
    len: usize,
    row_height: f32,
    row: RowFn,
    direction: Option<Direction>,
    overscroll: Option<f32>,
    offset: Option<Signal<f32>>,
    handle: Option<ScrollHandle>,
    on_scroll: Option<OnScroll>,
    sticky: Option<Element>,
    scrollbar: Option<Scrollbar>,
    thumb_fill: Option<Material>,
    bounce: Option<bool>,
) -> impl IntoElement {
    let direction = direction.unwrap_or(Direction::Vertical);
    let overscroll = overscroll.unwrap_or(DEFAULT_OVERSCROLL);
    let scrollbar = scrollbar.unwrap_or(Scrollbar::Auto);
    let bounce = bounce.unwrap_or(true);
    let row_size = row_height.max(1.0);

    let owned = use_scroll(0.0);
    let offset_sig = offset
        .or_else(|| handle.clone().map(|h| h.offset))
        .unwrap_or_else(|| owned.offset.clone());
    let max_sig = handle.map(|h| h.max).unwrap_or_else(|| owned.max.clone());
    let viewport_ref = use_ref();
    let content_ref = use_ref();
    let thumb_pos = use_signal(0.0f32);
    let thumb_size = use_signal(0.0f32);
    let thumb_travel = use_signal(0.0f32);
    let thumb_op = use_signal(0.0f32);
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
    let window = use_signal((0usize, initial_end));

    let Some(scope) = current_scope() else {
        no_scope()
    };
    macro_rules! memo {
        ($t:ty, $init:expr) => {{
            let slot = next_slot(&scope);
            scope
                .is_stable()
                .then(|| recall_value::<$t>(&scope, slot))
                .flatten()
                .unwrap_or_else(|| {
                    let fresh = $init;
                    if scope.is_stable() {
                        remember_value(&scope, slot, &fresh);
                    }
                    fresh
                })
        }};
    }
    let fling: Rc<Cell<f32>> = memo!(Rc<Cell<f32>>, Rc::new(Cell::new(0.0f32)));
    let gesture: Rc<ScrollGesture> = memo!(
        Rc<ScrollGesture>,
        Rc::new(ScrollGesture {
            start: Cell::new(0.0),
            locked_out: Cell::new(false)
        })
    );
    let held: Rc<Cell<bool>> = memo!(Rc<Cell<bool>>, Rc::new(Cell::new(false)));
    let soft: Rc<Cell<bool>> = memo!(Rc<Cell<bool>>, Rc::new(Cell::new(false)));
    let hovered: Rc<Cell<bool>> = memo!(Rc<Cell<bool>>, Rc::new(Cell::new(false)));

    let clamp_slot = next_slot(&scope);
    let existing_clamp = scope
        .is_stable()
        .then(|| recall_value::<Rc<ScrollClamp>>(&scope, clamp_slot))
        .flatten();
    if let Some(cell) = existing_clamp {
        cell.ensure_ticker(false);
    } else {
        let cell = Rc::new(ScrollClamp {
            direction,
            offset: offset_sig.clone(),
            max: max_sig.clone(),
            fling: Rc::clone(&fling),
            held: Rc::clone(&held),
            bounce,
            viewport: viewport_ref.clone(),
            content: content_ref.clone(),
            thumb_pos: thumb_pos.clone(),
            thumb_size: thumb_size.clone(),
            thumb_travel: thumb_travel.clone(),
            thumb_op: thumb_op.clone(),
            idle: Cell::new(f32::INFINITY),
            thumbs: scrollbar != Scrollbar::Hidden,
            on_scroll,
            last_emitted: Cell::new(f32::NAN),
            last_max: Cell::new(0.0),
            last_op: Cell::new(0.0),
            reveal: Cell::new(0.0),
            primed: Cell::new(false),
            was_beyond: Cell::new(false),
            soft: Rc::clone(&soft),
            hovered: Rc::clone(&hovered),
            ticker_generation: Cell::new(None),
        });
        if scope.is_stable() {
            remember_value(&scope, clamp_slot, &cell);
        }
        cell.ensure_ticker(true);
        scope
            .runtime()
            .borrow_mut()
            .register_post_layout(move |dt| cell.resolve(dt));
    }

    let tracker_slot = next_slot(&scope);
    let existing_tracker = scope
        .is_stable()
        .then(|| recall_value::<Rc<WindowTracker>>(&scope, tracker_slot))
        .flatten();
    if let Some(tracker) = existing_tracker {
        tracker.ensure_ticker(false);
    } else {
        let tracker = Rc::new(WindowTracker {
            direction,
            offset: offset_sig.clone(),
            view: viewport_ref.clone(),
            window: window.clone(),
            len,
            row_size,
            overscan,
            ticker_generation: Cell::new(None),
        });
        if scope.is_stable() {
            remember_value(&scope, tracker_slot, &tracker);
        }
        // Resolve on the clock path, not post-layout: tick runs before this
        // frame's drain, so an offset written since the last frame (input,
        // gesture, interval) rebuilds the row window IN the same frame. The
        // old post-layout registration set the window after layout, and the
        // segment drain only picked it up a frame later — one frame of
        // empty viewport per fast scroll/fling step, and at thumb-drag
        // speeds (huge px-per-event) that lag reads as rows appearing and
        // instantly vanishing.
        tracker.ensure_ticker(true);
        // Reproduction knob (read once, no cost unless armed): drive this
        // list like a wheel — `RIODE_VIRTUAL_WHEEL_PX` px per tick. Lets the
        // human and headless probes sweep a REAL list through the exact
        // pointer path without touching input devices.
        if let Some(px) = std::env::var("RIODE_VIRTUAL_WHEEL_PX")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            if px != 0.0 {
                let sig = offset_sig.clone();
                offset_sig.attach(Box::new(ReproWheel { sig, px }));
            }
        }
    }
    let total_extent = len as f32 * row_size;
    let window_sig = window.clone();
    let mut content_group = group()
        .absolute(true)
        .isolate_children(true)
        .direction(direction);
    content_group = match direction {
        Direction::Vertical => content_group
            .scroll_offset_y(offset_sig.clone())
            .width(Size::Percent(1.0))
            .height(total_extent),
        Direction::Horizontal => content_group
            .scroll_offset_x(offset_sig.clone())
            .height(Size::Percent(1.0))
            .width(total_extent),
    };

    content_group = content_group.bind_ref(content_ref).children_of(move || {
        let (s, e) = window_sig.get();
        (s..e)
            .map(|i| {
                let build = || match direction {
                    Direction::Vertical => group()
                        .key(format!("vrow-{i}"))
                        .absolute(true)
                        .width(Size::Percent(1.0))
                        .height(row_size)
                        .margin(Margin::top(i as f32 * row_size))
                        .children([(row.0)(i)])
                        .into_element(),
                    Direction::Horizontal => group()
                        .key(format!("vrow-{i}"))
                        .absolute(true)
                        .height(Size::Percent(1.0))
                        .width(row_size)
                        .margin(Margin::left(i as f32 * row_size))
                        .children([(row.0)(i)])
                        .into_element(),
                };
                match riode_core::reactive::Cx::current() {
                    Some(cx) => cx.enter_keyed(format!("vrow-{i}"), build),
                    None => build(),
                }
            })
            .collect()
    });

    let viewport = scroll_viewport_group(
        width,
        height,
        direction,
        overscroll,
        viewport_ref.clone(),
        &offset_sig,
        &max_sig,
        &fling,
        &held,
        &gesture,
        &viewport_ref,
        &thumb_pos,
        &thumb_size,
        bounce,
        &soft,
        &hovered,
    )
    .children([content_group.into_element()]);

    let viewport = match sticky {
        Some(pinned) => viewport.children([group().absolute(true).children([pinned]).into_element()]),
        None => viewport,
    };
    if scrollbar == Scrollbar::Hidden {
        return viewport.into_element();
    }
    viewport
        .children([scroll_thumb(
            direction,
            &offset_sig,
            &max_sig,
            &fling,
            &held,
            thumb_fill,
            &thumb_pos,
            &thumb_size,
            &thumb_travel,
            &thumb_op,
            bounce,
            &soft,
            &hovered,
        )])
        .into_element()
}
