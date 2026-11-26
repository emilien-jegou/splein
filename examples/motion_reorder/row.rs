// Responsibility: One draggable row.

use riode::dsl::flip::{use_flip, use_follow, use_ref, FlipHandle, FollowHandle, Trigger};
use riode::foundation::Transform;
use riode::prelude::*;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;
use std::rc::Rc;

use super::chrome::{hairline_dark, VERCEL_PILL};
use super::drag::RowSpec;
use super::glide::offset;
use super::{PAD, SETTLE};

fn row_content(index: usize, label: String) -> Element {
    view! {
            <g
                row
                w="fill"
                h="fill"
                rounded=14
                fill={VERCEL_PILL}
                after_children={Stroke::new(1.0, hairline_dark())}
                align_v="center"
                gap=24
                mx=2
            >
                <g ml=16>
                    <text s=13 weight=700 color={Color::white_alpha(0.70)}>{index + 1}</text>
                </g>
                <text s=14 weight=600 color={Color::WHITE}>{label}</text>
                <g w="fill" />
                <g mr=16>
                    <text s=12 color={Color::white_alpha(0.6)}>"drag me"</text>
                </g>
            </g>
    }
    .into_element()
}

struct DragAttach {
    drag: Rc<super::drag::Drag>,
    label: String,
    flip_handle: FlipHandle,
    follow_handle: FollowHandle,
    displayed: Computed<Transform>,
    z_mine: Signal<i32>,
    landing: Signal<bool>,
}

fn drag_attach(attach: DragAttach) -> Drag {
    let DragAttach {
        drag,
        label,
        flip_handle,
        follow_handle,
        displayed,
        z_mine,
        landing,
    } = attach;
    let grab_drag = Rc::clone(&drag);
    let grab_label = label.clone();
    let grab_flip = flip_handle.clone();
    let step_drag = Rc::clone(&drag);
    let step_label = label.clone();
    let end_drag = Rc::clone(&drag);
    let end_flip = flip_handle.clone();
    Drag::start(drag.gesture_at)
        .grab({
            move |event: &PointerEvent| {
                grab_flip.set_paused(true);
                grab_drag.z_top.update(|z| *z += 1);
                z_mine.set(grab_drag.z_top.get());
                let centre = grab_drag
                    .slots()
                    .get(grab_drag.slot_of(&grab_label))
                    .map(|r| r.y + r.height * 0.5)
                    .unwrap_or(event.position.y);
                grab_drag.grab_dy.set(event.position.y - centre);
                grab_drag.held.set(Some(grab_label.clone()));
            }
        })
        .step({
            move |info: &DragInfo| {
                let centre = info.position.y - step_drag.grab_dy.get();
                step_drag.want_centre.set(Some(centre));
                let from = step_drag.slot_of(&step_label);
                if let Some(to) = step_drag.target_slot(centre) {
                    step_drag.move_row(from, to);
                }
            }
        })
        .end({
            move |_info: &DragInfo| {
                follow_handle.resolve_now();
                end_flip.reseed(displayed.get());
                landing.set(true);
                end_drag.held.set(None);
                end_drag.want_centre.set(None);
                end_drag.grab_dy.set(0.0);
            }
        })
}

fn pointer_up_handler(
    drag: Rc<super::drag::Drag>,
    flip_handle: FlipHandle,
) -> impl Fn(&PointerEvent) {
    move |_: &PointerEvent| {
        flip_handle.set_paused(false);
        drag.held.set(None);
        drag.want_centre.set(None);
    }
}

/// One row: its own FLIP, its own pointer follow, and the two summed into one transform.
#[component]
pub fn Row(index: usize, spec: RowSpec) -> impl IntoElement {
    let drag = spec.drag.clone();
    let label = spec.label.clone();

    // A handle to this row's own box, recalled across rebuilds.
    let row_ref = use_ref();

    let (flip_sig, flip_handle) =
        use_flip(row_ref.clone(), drag.revision.map(Trigger::from), SETTLE);

    let (follow_sig, follow_handle) = use_follow(row_ref.clone(), drag.want_centre, drag.grab_dy);

    // Only a held row follows the pointer.
    let is_held = computed!({
        let held = drag.held;
        let label = label.clone();
        move || held.get().as_deref() == Some(label.as_str())
    });
    // Landing flag: true from release until the flip spring rests.
    let landing = use_signal(false);
    // This row's paint level, taken from the shared high-water mark on every grab.
    let z_mine = use_signal(0i32);
    use_effect_post_layout({
        let flip_handle = flip_handle.clone();
        move |_| {
            if landing.get() && !flip_handle.is_running() {
                landing.set(false);
                z_mine.set(0);
            }
        }
    });
    // Only the held row follows the pointer. `want_centre` is global intent.
    let follow = computed!({
        let is_held = is_held.clone();
        move || {
            if is_held.get() {
                follow_sig.get()
            } else {
                Transform::IDENTITY
            }
        }
    });
    let elevation = computed!({
        let is_held = is_held.clone();
        move || {
            if is_held.get() || landing.get() {
                z_mine.get()
            } else {
                0
            }
        }
    });

    let displayed = offset(flip_sig, follow);

    let displayed_sig = use_signal(Transform::IDENTITY);
    use_effect_post_layout({
        let displayed = displayed.clone();
        move |_dt| {
            displayed_sig.set_if_changed(displayed.get());
        }
    });

    view! {
        <g
            key={format!("row-{label}")}
            ref={row_ref}
            col
            w="fill"
            h="fill"
            py={PAD}
            transform={displayed_sig}
            z={elevation}
            attach={drag_attach(DragAttach {
                drag: drag.clone(),
                label: label.clone(),
                flip_handle: flip_handle.clone(),
                follow_handle,
                displayed: displayed.clone(),
                z_mine,
                landing,
            })}
            on:pointer-up={pointer_up_handler(drag.clone(), flip_handle)}
        >
            {row_content(index, label.clone())}
        </g>
    }
}
