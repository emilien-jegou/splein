// Responsibility: The layout_id registry — last known rects of shared elements, and the
// hand-off hook that springs a mount from the previous holder's rect.
//
// One id, one element at a time (§5.2). The unmounting element records its
// absolute rect here (from `purge_node`, while its state is still readable);
// the mounting element reads it once and springs from that rect to wherever
// layout put it — `FlipHandle::reseed` does the spring. The whole
// shared-element transition is: record on unmount, reseed on mount, and the
// entry is spent.

use crate::dsl::element_ref::ElementRef;
use crate::dsl::flip::FlipHandle;
use crate::foundation::ResolvedRect;
use crate::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use crate::reactive::ReactiveRuntime;
use std::cell::{Cell, RefCell};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// One id, one rect at a time. Written by the unmounting holder, read by the
/// mounting holder.
thread_local! {
    static REGISTRY: RefCell<FxHashMap<Box<str>, ResolvedRect>> =
        RefCell::new(FxHashMap::default());
}

/// Records the last absolute rect of a shared element. Called by
/// `purge_node` while the unmounting node is still readable.
pub fn record(id: impl Into<Box<str>>, rect: ResolvedRect) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().insert(id.into(), rect);
    });
}

/// Takes the recorded rect for `id`, if a previous holder left one.
pub fn take(id: &str) -> Option<ResolvedRect> {
    REGISTRY.with(|registry| registry.borrow_mut().remove(id))
}

/// The shared-element hand-off: springs `target` from the rect a previous
/// holder of `id` left behind (if any) to wherever layout puts it.
///
/// Call where the mounting element builds, with the same flip cell that
/// animates its ordinary moves:
///
/// ```ignore
/// let (transform, handle) = use_flip(target.clone(), trigger, Spring::snappy());
/// use_layout_id("hero", &target, &handle, Spring::snappy());
/// ```
///
/// The rect is resolved at the first post-layout sample of the mounting
/// holder — the unmounting holder wrote it before its state was gone, the
/// registry is spent once, and the reseed is remembered so nothing re-arms.
pub fn use_layout_id(
    id: &'static str,
    target: &ElementRef,
    handle: &FlipHandle,
    spring: crate::anim::Spring,
) {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    // One shot per holder: the once-flag lives in the hook memory slot, so a
    // rebuild recalls the same spent flag instead of re-arming.
    let used = if scope.is_stable() {
        recall_value::<Rc<Cell<bool>>>(&scope, slot)
    } else {
        None
    };
    let used = used.unwrap_or_else(|| {
        let used = Rc::new(Cell::new(false));
        if scope.is_stable() {
            remember_value(&scope, slot, &used);
        }
        used
    });
    if used.get() {
        return;
    }

    let runtime = scope.runtime();
    let target = target.clone();
    let handle = handle.clone();
    runtime.borrow_mut().register_post_layout(Box::new(move |_dt| {
        if used.get() {
            return;
        }
        let Some(rect) = take(id) else {
            return;
        };
        let Some(now) = target.position() else {
            return;
        };
        // The old holder's centre to the new holder's centre: the offset the
        // element springs from, so the shared element visibly travels.
        let dx = rect.x + rect.width * 0.5 - now.x;
        let dy = rect.y + rect.height * 0.5 - now.y;
        handle.reseed(crate::foundation::Transform::from_translation(dx, dy));
        used.set(true);
    }));
}
