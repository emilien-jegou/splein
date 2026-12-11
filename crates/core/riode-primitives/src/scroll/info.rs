// Responsibility: The scroll reader — `ScrollInfo` derived from a per-axis offset signal.

use riode_core::reactive::computed::Computed;
use riode_core::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use riode_core::reactive::readable::Readable;
use riode_core::reactive::use_signal;
use riode_core::reactive::Signal;
use std::cell::RefCell;
use std::rc::Rc;

/// A read of one scroll axis: where it is, how far through, which way.
///
/// A pure reader over the landed per-axis signals — never an owner of the
/// physics. `progress` and `dir` are derived from the same offset signal, one
/// computation, so anything bound to them glides with the axis retarget that
/// keeps fling velocity (wheel mid-fling retargets, never resets).
#[derive(Clone)]
pub struct ScrollInfo {
    /// The offset signal the info reads — the same one the viewport publishes.
    pub offset: Signal<f32>,
    /// `offset / max`, clamped to `0.0..=1.0`; `0.0` while `max` is unknown.
    pub progress: Computed<f32>,
    /// The last direction the offset moved: `1.0` down/right, `-1.0` up/left,
    /// `0.0` before any movement.
    pub dir: Signal<f32>,
}

/// Wraps a per-axis offset signal (and its max) in a [`ScrollInfo`].
///
/// The offset signal is consumed, not created: pass the handle's
/// `offset`/`max` or the `scroll_offset_y` binding the content child carries.
/// The hook recalls across rebuilds so the direction watch is armed once.
pub(crate) fn use_scroll_info(offset: Signal<f32>, max: impl Readable<f32> + 'static) -> ScrollInfo {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(info) = recall_value::<ScrollInfo>(&scope, slot) {
            return info;
        }
    }

    let dir = use_signal(0.0);
    let previous = Rc::new(RefCell::new(offset.get()));
    offset.watch(move |value| {
        let delta = value - *previous.borrow();
        *previous.borrow_mut() = *value;
        if delta.abs() > f32::EPSILON {
            dir.set(delta.signum());
        }
    });
    let max = Rc::new(max);
    let progress = Computed::new(
        scope.runtime(),
        move || {
            let max = max.read();
            if max <= 0.0 {
                0.0
            } else {
                (offset.get() / max).clamp(0.0, 1.0)
            }
        },
    );
    let info = ScrollInfo {
        offset,
        progress,
        dir,
    };
    if scope.is_stable() {
        remember_value(&scope, slot, &info);
    }
    info
}

#[cfg(test)]
#[path = "info_tests.rs"]
mod info_tests;

/// `.scroll_info(max)` on an offset signal — [`use_scroll_info`] with the offset as the receiver.
///
/// The offset is what the reader has ("how far this axis has moved"), and the max is what it needs
/// saying about it, so the offset is the subject: `offset.scroll_info(content_h)`. Direction and
/// progress are fields of what comes back.
pub trait ScrollInfoExt {
    /// Wraps this offset (and its max) in a [`ScrollInfo`].
    fn scroll_info(&self, max: impl Readable<f32> + 'static) -> ScrollInfo;
}

impl ScrollInfoExt for Signal<f32> {
    fn scroll_info(&self, max: impl Readable<f32> + 'static) -> ScrollInfo {
        use_scroll_info(*self, max)
    }
}
