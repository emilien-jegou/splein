// Responsibility: Installing one settling clamp per enabled scroll channel, and the thumb signals each publishes.

use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollClamp;
use super::handle::{ScrollHandle, Scrollbar};
use super::THUMB_WIDTH;
use super::report::{OnScroll, ScrollReport};
use super::motion::ScrollMotion;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::reactive::hooks::{
    next_slot, recall_value, remember_value, HookScope,
};
use riode_core::reactive::{use_signal, Signal};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The thumb signals one channel publishes: where its bar sits, how long it is, how far it may
/// travel, how opaque it is, and how thick — the last one eases with the pointer over the bar.
pub(super) struct ChannelSignals {
    pub(super) thumb_pos: Signal<f32>,
    pub(super) thumb_size: Signal<f32>,
    pub(super) thumb_travel: Signal<f32>,
    pub(super) thumb_op: Signal<f32>,
    pub(super) thumb_w: Signal<f32>,
}

impl ChannelSignals {
    /// Allocates one channel's thumb signals.
    ///
    /// Both channels are allocated whatever the axis set turns out to be: a hook order that followed
    /// `axis=` would shift every slot after it the first time an app changed the prop.
    pub(super) fn use_signals() -> Self {
        Self {
            thumb_pos: use_signal(0.0f32),
            thumb_size: use_signal(0.0f32),
            thumb_travel: use_signal(0.0f32),
            thumb_op: use_signal(0.0f32),
            thumb_w: use_signal(THUMB_WIDTH),
        }
    }
}

pub(super) struct ClampArgs<'a> {
    pub(super) channel: &'a ScrollAxisChannel,
    pub(super) motion: Rc<RefCell<ScrollMotion>>,
    pub(super) signals: &'a ChannelSignals,
    pub(super) bounce: bool,
    pub(super) viewport: &'a ElementRef,
    pub(super) content: &'a ElementRef,
    pub(super) scrollbar: Scrollbar,
    pub(super) report: Rc<ScrollReport>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
}

pub(super) fn install_clamp(scope: &HookScope, args: ClampArgs<'_>) {
    let ClampArgs {
        channel,
        motion,
        signals,
        bounce,
        viewport,
        content,
        scrollbar,
        report,
        hovered,
    } = args;
    let slot = next_slot(scope);
    let existing = scope
        .is_stable()
        .then(|| recall_value::<Rc<ScrollClamp>>(scope, slot))
        .flatten();
    if let Some(cell) = existing {
        cell.ensure_ticker(false);
        return;
    }
    let cell = Rc::new(ScrollClamp {
        direction: channel.direction,
        motion,
        offset: channel.offset,
        velocity: channel.velocity,
        max: channel.max,
        bounce,
        viewport: viewport.clone(),
        content: content.clone(),
        thumb_pos: signals.thumb_pos,
        thumb_size: signals.thumb_size,
        thumb_travel: signals.thumb_travel,
        thumb_op: signals.thumb_op,
        thumb_w: signals.thumb_w,
        idle: Cell::new(f32::INFINITY),
        thumbs: scrollbar != Scrollbar::Hidden,
        always_visible: scrollbar == Scrollbar::Visible,
        report,
        last_emitted: Cell::new(f32::NAN),
        last_max: Cell::new(0.0),
        last_op: Cell::new(0.0),
        reveal: Cell::new(0.0),
        primed: Cell::new(false),
        bar_hovered: Rc::clone(hovered),
        ticker_generation: Cell::new(None),
    });
    if scope.is_stable() {
        remember_value(scope, slot, &cell);
    }
    cell.ensure_ticker(true);
    scope
        .runtime()
        .borrow_mut()
        .register_post_layout(move |dt| cell.resolve(dt));
}

pub(super) struct ChannelClamps<'a> {
    pub(super) axes: ScrollAxes,
    pub(super) handle: &'a ScrollHandle,
    pub(super) x: &'a ChannelSignals,
    pub(super) y: &'a ChannelSignals,
    pub(super) bounce: bool,
    pub(super) viewport: &'a ElementRef,
    pub(super) content: &'a ElementRef,
    pub(super) scrollbar: Scrollbar,
    pub(super) on_scroll: Option<OnScroll>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
}

/// One clamp per enabled channel: the physics was always per-axis, so a two-axis viewport is two of
/// them, each settling its own offset against its own extent.
pub(super) fn install_channel_clamps(scope: &HookScope, args: ChannelClamps<'_>) {
    let ChannelClamps {
        axes,
        handle,
        x,
        y,
        bounce,
        viewport,
        content,
        scrollbar,
        on_scroll,
        hovered,
    } = args;
    // One report for the viewport, so both channels land in the same pair and the callback is written
    // once. A one-axis viewport still builds it: the disabled channel simply never notes.
    let report = Rc::new(ScrollReport::new(on_scroll));
    if axes.x {
        install_clamp(
            scope,
            ClampArgs {
                channel: &handle.x,
                motion: handle.x.motion(),
                signals: x,
                bounce,
                viewport,
                content,
                scrollbar,
                report: Rc::clone(&report),
                hovered,
            },
        );
    }
    if axes.y {
        install_clamp(
            scope,
            ClampArgs {
                channel: &handle.y,
                motion: handle.y.motion(),
                signals: y,
                bounce,
                viewport,
                content,
                scrollbar,
                report: Rc::clone(&report),
                hovered,
            },
        );
    }
}
