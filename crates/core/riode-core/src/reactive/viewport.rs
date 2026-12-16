// Responsibility: The viewport-progress reader — how far a box has crossed the viewport.
//
// A per-frame imperative read over the element's resolved rect (the post-layout
// slot is the honest place: the rect exists only after layout), written into a
// signal the reactive graph consumes. The threshold boolean and any range
// mapping are derived with `.map()` — one primitive, no second API.

use super::imports::ElementRef;
use super::hooks::{use_effect_post_layout, use_signal, use_window_size};
use super::Signal;
use super::computed::Computed;

/// `0.0→1.0` as the bound box crosses the viewport: `0.0` when its top enters
/// the viewport bottom, `1.0` when its bottom leaves the viewport top — the
/// same framing Motion's `useScroll({ target, offset: ["start end", "end start"] })`
/// uses. `0.0` while the ref is unbound or unmounted.
///
/// The threshold boolean is derived, never a second hook:
///
/// ```ignore
/// let p = card.viewport_progress();
/// let in_view = p.map(|v| v >= 0.5);
/// ```
pub(crate) fn viewport_progress_hook(ref_handle: &ElementRef) -> Signal<f32> {
    let handle = ref_handle.clone();
    let viewport = use_window_size();
    let progress = use_signal(0.0);
    use_effect_post_layout(move |_dt| {
        let viewport_h = viewport.get().h;
        let Some(rect) = handle.rect() else {
            return;
        };
        // One formula, two readers: this hook and the engine's timeline step both ask
        // `crossing`, so a scrub declared on the element and a progress read in Rust cannot
        // disagree about where the box is.
        progress.set_if_changed(crate::anim::scroll_range::crossing(
            rect.y,
            rect.height,
            viewport_h,
        ));
    });
    progress
}

/// Motion's `whileInView` half: whether the box has crossed `threshold` of
/// the viewport. One primitive, no second API — this is
/// `card.viewport_progress().map(|v| v >= threshold)` given a name.
pub(crate) fn in_view_hook(ref_handle: &ElementRef, threshold: f32) -> Computed<bool> {
    viewport_progress_hook(ref_handle).map(move |v| v >= threshold)
}

impl ElementRef {
    /// How far this box has crossed the viewport, `0.0→1.0` — see
    /// [`viewport_progress_hook`], whose only caller this is.
    ///
    /// A ref is already a query object (`rect`, `center`, `size`, `child_rects`), and the question
    /// is about the ref, not about a free function: `card.viewport_progress()` puts the subject
    /// first. The hook slot is claimed exactly once, here, so `.once()` and a rebuilt row behave as
    /// they did when the subject was an argument.
    pub fn viewport_progress(&self) -> Signal<f32> {
        viewport_progress_hook(self)
    }

    /// Whether this box has crossed `threshold` of the viewport — the derived boolean, named.
    pub fn in_view(&self, threshold: f32) -> Computed<bool> {
        in_view_hook(self, threshold)
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::viewport_progress_hook;
    use super::super::imports::ElementRef;
    use super::super::imports::{ChildSegment, Element};
    use super::super::imports::{Key, Position, Sizing, Size, Transform};
    use super::super::imports::{Engine, FrameReport};
    use std::rc::Rc;

    #[test]
    #[ntest::timeout(30_000)]
    fn the_box_crossing_the_viewport_reports_progress() {
        let mut engine = Engine::headless(400, 300);
        let box_ref = ElementRef::new(engine.runtime());
        let read = engine.signal(0.0f32);
        let read_mirror = read;
        let box_ref_for_body = box_ref.clone();
        let segments = vec![ChildSegment::Dynamic(Rc::new(move || {
            // A keyed scope: the post-layout registration must be recalled
            // across rebuilds, and an anonymous scope never recalls.
            let cx = crate::reactive::Cx::expect_current();
            let box_ref_for_hook = box_ref_for_body.clone();
            cx.enter_keyed("viewport", move || {
                let progress = viewport_progress_hook(&box_ref_for_hook);
                let box_ref = box_ref_for_hook.clone();
                progress.watch(move |v| read_mirror.set(*v));
                vec![Element::new(crate::dsl::ContainerDef {
                    camera: None,
                    placement: Default::default(),
                self_align: None,
                self_justify: None,
                sharing: Default::default(),
                slot: Default::default(),
                #[cfg(feature = "devtools")]
                props: Vec::new(),
                key: Some(Key::from("box")),
                providers: Vec::new(),
                core: Default::default(),
                width: Some(Sizing::of(Size::Fixed(100.0))),
                height: Some(Sizing::of(Size::Fixed(100.0))),
                transform: Transform::IDENTITY,
                paint: Default::default(),
                layout: Default::default(),
                padding: Default::default(),
                clip: Default::default(),
                is_overlay: false,
                has_layer: false,
                scrollable: false,
                overscroll: 0.0,
                exit: None,
                enter: None,
                scroll_timeline: None,
                isolate_children: false,
                disabled: false,
                selected: false,
                aspect_ratio: None,
                presence: Default::default(),
                visible: true,
                hit_test: Default::default(),
                activation: Default::default(),
                cursor: None,
                accessibility: crate::a11y::Accessibility::default(),
                handlers: Default::default(),
                element_ref: Some(box_ref),
                portal_ref: None,
                bindings: Default::default(),
                child_segments: Vec::new(),
                axes: None,
                layout_id: None,
                layout_motion: None,
                })]
            })
        }))];
        let bindings = crate::tree::binding::DynamicBindings {
            children: Some(segments.clone()),
            ..Default::default()
        };
        let root = Element::new(crate::dsl::ContainerDef {
            camera: None,
            placement: Default::default(),
            self_align: None,
            self_justify: None,
            sharing: Default::default(),
            slot: Default::default(),
            #[cfg(feature = "devtools")]
            props: Vec::new(),
            key: None,
            providers: Vec::new(),
            core: Default::default(),
            width: Some(Sizing::of(Size::Fixed(400.0))),
            height: Some(Sizing::of(Size::Fixed(300.0))),
            transform: Transform::IDENTITY,
            paint: Default::default(),
            layout: Default::default(),
            padding: Default::default(),
            clip: Default::default(),
            is_overlay: false,
            has_layer: false,
            scrollable: false,
            overscroll: 0.0,
            exit: None,
            enter: None,
            scroll_timeline: None,
            isolate_children: false,
            disabled: false,
            selected: false,
            aspect_ratio: None,
            presence: Default::default(),
            visible: true,
            hit_test: Default::default(),
            activation: Default::default(),
            cursor: None,
            accessibility: crate::a11y::Accessibility::default(),
            handlers: Default::default(),
            element_ref: None,
            portal_ref: None,
            child_segments: segments,
            bindings,
            axes: None,
            layout_id: None,
            layout_motion: None,
        });
        engine.mount(root);
        let FrameReport { .. } = engine.frame();
        // The first frame's post-layout may run before the hook registered;
        // one more frame guarantees the reader is live.
        engine.advance(1.0 / 60.0);
        let FrameReport { .. } = engine.frame();
        let _ = &read;
        // The box sits fully inside the viewport: its top is above the bottom,
        // so progress is past zero.
        assert!(read.get() > 0.0, "progress started climbing: {}", read.get());
        assert!(read.get() < 1.0, "not fully crossed: {}", read.get());
    }
}
