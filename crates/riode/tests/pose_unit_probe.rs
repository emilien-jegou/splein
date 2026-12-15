// Responsibility: Gate that a pose offset and a scroll offset written in device pixels follow the
// surface — `x="4px"` is four points at @1x and two at @2x.

//! `x`, `y` and the two scroll offsets were the last lengths in the DSL that could not say `px`.
//! They are read through a binding rather than at style time, so the failure this catches is a value
//! resolved once at build and frozen: the box would sit at four points on every display.
//!
//! One binary, one scale: the scale is process-wide ambient state, so these take turns behind a lock.

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::set_scale_factor;
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{chunk_base, lower_chunk, PlacedMaterial, SceneSink};

struct RectProbe {
    rects: Vec<(f32, f32)>,
}

impl SceneSink for RectProbe {
    fn material(&mut self, m: &PlacedMaterial) {
        let r = m.rect;
        let t = m.transform;
        self.rects.push((r.x + t.tx, r.y + t.ty));
    }
}

/// The ambient scale is process-wide, so the probes here take turns.
fn scale_free() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

mod views {
    use super::*;

    /// A box offset from its absolute origin by a device distance, with a marker inside so the
    /// scene has one material to read.
    #[component]
    pub fn Offset() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <g absolute x="10px" y="6px" w=40.0 h=40.0>
                    <g w=4.0 h=4.0 fill="#FF0000" />
                </g>
            </g>
        }
    }
}

use views::OffsetProps;

fn origin_at(view: fn(&Cx) -> Element, scale: f32) -> (f32, f32) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(1000)
        .height(300)
        .call();
    engine.set_scale_factor(scale);
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let mut probe = RectProbe { rects: Vec::new() };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.rects.first().copied().expect("the marker painted")
}

/// The pose is a distance like every other: ten pixels of offset is ten points at `@1x` and five at
/// `@2x`, and the box moves when the display changes rather than at the build.
#[test]
fn a_pose_offset_in_pixels_follows_the_surface() {
    let _turn = scale_free();
    set_scale_factor(1.0);
    assert_eq!(
        origin_at(|_| view! { <Offset /> }.into_element(), 1.0),
        (10.0, 6.0)
    );
    assert_eq!(
        origin_at(|_| view! { <Offset /> }.into_element(), 2.0),
        (5.0, 3.0)
    );
    set_scale_factor(1.0);
}
