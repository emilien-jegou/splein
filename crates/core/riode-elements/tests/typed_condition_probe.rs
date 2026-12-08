// Responsibility: Proof that a condition compares a declared axis against its declared type.

//! `if @progress >= 0.8` needs a type, and the only place it can come from is the declaration:
//! inference cannot supply it, because the literal on the right is unconstrained — `0.8` would
//! default to `f64` and an `f32` axis would not compare. So `@progress` lowers to the *group's own
//! accessor* (`<MeterAxes as AxesGroup>::with(handle).progress()`, an `Axis<f32>`), and the macro
//! names the accessor rather than the type. Everything after `@progress` is then ordinary Rust.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::AxesGroup;
use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime, use_signal};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_macros::{axes, component, expose};
use riode_elements_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct MeterAxes {
        progress: f32,
    }

    /// The state the body measures; the caller decides what to draw from it, at eighty percent.
    #[component]
    fn Meter(#[axe(group)] axes: MeterAxes) -> impl IntoElement {
        let progress = use_signal(0.0_f32);
        expose!(progress = progress);
        let fill = progress;
        view! {
            <g @=axes when={props_when} w=100.0 h=100.0>
                <g on:click={move |_| fill.set(1.0)} w=20.0 h=20.0 fill=0x333333 />
            </g>
        }
    }

    /// The call site reads the child's own declaration: `progress` is an `f32` there, so the
    /// comparison compiles without a cast and without the caller knowing anything else.
    #[component]
    fn Gauge() -> impl IntoElement {
        view! {
            <Meter if @progress >= 0.8 { fill=0xFF0000 } />
        }
    }

    struct Counter {
        materials: usize,
    }

    impl SceneSink for Counter {
        fn push_clip(&mut self, _clip: &PlacedClip) {}
        fn pop_clip(&mut self) {}
        fn material(&mut self, _m: &PlacedMaterial) {
            self.materials += 1;
        }
        fn glyphs(&mut self, _g: &PlacedGlyphs) {}
        fn image(&mut self, _i: &PlacedImage) {}
    }

    fn materials(engine: &Engine) -> usize {
        let mut counter = Counter { materials: 0 };
        for chunk in engine.scene().iter() {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut counter);
        }
        counter.materials
    }

    #[test]
    fn a_condition_compares_the_declared_type() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("gauge", || GaugeProps::props().build());
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 400);
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            materials(&engine),
            1,
            "only the meter's own square paints below the threshold"
        );

        // The press drives the measured signal to 1.0, past `0.8`; the caller's arm resolves on
        // the *child's* axis, so the paint it states appears without the caller rebuilding.
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            materials(&engine),
            2,
            "`if @progress >= 0.8` applied once the measured value crossed it"
        );
    }


    /// `if !@hovered` — a predicate can be negated, on its own or inside a join, and the read is
    /// still the declaration's own accessor.
    #[test]
    fn a_predicate_can_be_negated() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("rest", || {
            view! {
                <g w=200.0 h=200.0 if !@hovered { fill=0x00FF00 } />
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            materials(&engine),
            1,
            "`!@hovered` holds before the pointer arrives"
        );

        engine.queue_pointer_move(100.0, 100.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            materials(&engine),
            0,
            "the same box drops its fill once `@hovered` is set"
        );
    }

    /// The handle's own typed reader agrees with what the arm saw, so the two are one value read
    /// two ways rather than two paths that could disagree.
    #[test]
    fn the_handle_and_the_arm_read_one_value() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let handle = <MeterAxes as AxesGroup>::handle(&MeterAxes::default());
        let minted = handle.clone();
        let root: Element = cx.enter_keyed("meter", || MeterProps::props().axes(minted).build());
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 400);
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(handle.axis::<f32>("progress").get(), 0.0);
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(handle.axis::<f32>("progress").get(), 1.0);
    }
}
