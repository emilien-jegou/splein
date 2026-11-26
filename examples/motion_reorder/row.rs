// Responsibility: One draggable row.

use riode::dsl::flip::{use_flip, use_follow, use_ref, Trigger};
use riode::foundation::Transform;
use riode::prelude::*;
use riode_primitives::props::{fill, rounded};
use riode_primitives::Stroke;

use super::chrome::{hairline_dark, VERCEL_PILL};
use super::drag::RowSpec;
use super::glide::offset;
use super::{PAD, SETTLE};

/// One row: its own FLIP, its own pointer follow, and the two summed into one transform.
#[component]
pub fn Row(index: usize, spec: RowSpec) -> impl IntoElement {
    let drag = spec.drag.clone();
    let label = spec.label.clone();

    // A handle to this row's own box, recalled across rebuilds.
    let row_ref = use_ref();

    let (flip_sig, flip_handle) = use_flip(row_ref.clone(), drag.revision.map(Trigger::from), SETTLE);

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
        let landing = landing;
        let z_mine = z_mine;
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
        let landing = landing;
        let z_mine = z_mine;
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
        let displayed_sig = displayed_sig;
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
            attach={{
                let drag = drag.clone();
                let label = label.clone();
                let follow_handle = follow_handle;
                let displayed = displayed;
                let landing = landing;
                let flip_handle = flip_handle.clone();
                Drag::start(drag.gesture_at)
                    .grab({
                        let drag = drag.clone();
                        let label = label.clone();
                        let flip_handle = flip_handle.clone();
                        move |event: &PointerEvent| {
                            flip_handle.set_paused(true);
                            drag.z_top.update(|z| *z += 1);
                            z_mine.set(drag.z_top.get());
                            let centre = drag
                                .slots()
                                .get(drag.slot_of(&label))
                                .map(|r| r.y + r.height * 0.5)
                                .unwrap_or(event.position.y);
                            drag.grab_dy.set(event.position.y - centre);
                            drag.held.set(Some(label.clone()));
                        }
                    })
                    .step({
                        let drag = drag.clone();
                        let label = label.clone();
                        move |info: &DragInfo| {
                            let centre = info.position.y - drag.grab_dy.get();
                            drag.want_centre.set(Some(centre));

                            let from = drag.slot_of(&label);
                            if let Some(to) = drag.target_slot(centre) {
                                drag.move_row(from, to);
                            }
                        }
                    })
                    .end({
                        let drag = drag.clone();
                        let flip_handle = flip_handle.clone();
                        move |_info: &DragInfo| {
                            follow_handle.resolve_now();
                            flip_handle.reseed(displayed.get());
                            landing.set(true);
                            drag.held.set(None);
                            drag.want_centre.set(None);
                            drag.grab_dy.set(0.0);
                        }
                    })
            }}
            on:pointer-up={{
                let drag = drag.clone();
                let flip_handle = flip_handle;
                move |_: &PointerEvent| {
                    flip_handle.set_paused(false);
                    drag.held.set(None);
                    drag.want_centre.set(None);
                }
            }}
        >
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
        </g>
    }
}
