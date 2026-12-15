// Responsibility: Proof that `expose!` turns a body's own signal into an axis a caller can read.

//! A declared axis and a published source are the two halves of the same fact: the declaration says
//! `open` exists, `expose!(open = is_open)` says it is the body's signal. The caller then writes an
//! ordinary conditional — `if @open { tone=… }` — and the prop follows the signal without the
//! calling body running again.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use riode_core::dsl::axis::AxesGroup;
use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_macros::{axes, component, expose};
use riode_primitives::props::stroke as stroke_prop;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct PanelAxes {
        open: bool,
    }

    /// Counts the caller's body runs: a published axis must not make the caller rebuild.
    static HOST_RUNS: AtomicUsize = AtomicUsize::new(0);

    #[component]
    fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
        // The state the component keeps, and the line that makes it public. Nothing else bridges
        // the two: no signal in the signature, no callback, no handle at the call site.
        let open = use_signal(false);
        expose!(open = open);
        let toggle = open;
        view! {
            <g @=axes w=100.0 h=100.0>
                <g on:click={move |_| toggle.toggle()} w=20.0 h=20.0 fill=0x333333 />
            </g>
        }
    }

    #[component]
    fn Host() -> impl IntoElement {
        HOST_RUNS.fetch_add(1, Ordering::SeqCst);
        view! {
            <Panel if @open { fill=0xFF0000 } />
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

    /// A typed axis: the declaration promises an `f32`, the body publishes whatever it measures,
    /// and the box derives its own condition from it in Rust. This is the half the DSL cannot
    /// spell yet (`if @progress > 0.8` needs `@name` in value position); the store is already
    /// typed, so the body uses it directly.
    #[axes]
    pub struct MeterAxes {
        progress: f32,
    }

    #[component]
    fn Meter(#[axe(group)] axes: MeterAxes) -> impl IntoElement {
        let progress = use_signal(0.0_f32);
        expose!(progress = progress);
        // The group generates one typed reader per declared field, so the body does not respell
        // the name it declared nor its type.
        let measured = axes.progress();
        let handle = axes.handle();
        let bump = progress;
        let base = riode_primitives::group::group()
            .axes(handle)
            .w(100.0)
            .h(100.0)
            .prop_when::<stroke_prop>(
                move || measured.get() > 0.5,
                (riode_core::foundation::Measure::from(2.0), 0xFF0000_u32),
            );
        base.child(view! { <g on:click={move |_| bump.set(1.0)} w=20.0 h=20.0 fill=0x333333 /> })
    }

    #[test]
    fn a_typed_axis_carries_a_value_the_dsl_cannot_spell_yet() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let handle = <MeterAxes as AxesGroup>::handle(&MeterAxes::default());
        let minted = handle.clone();
        let root: Element = cx.enter_keyed("meter", || MeterProps::props().axes(minted).build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(400)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            handle.axis::<f32>("progress").get_or(0.0),
            0.0,
            "the published source is the signal's current value"
        );
        assert_eq!(materials(&engine), 1, "no stroke while the measure is low");

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            handle.axis::<f32>("progress").get_or(0.0),
            1.0,
            "the source follows the signal"
        );
        assert_eq!(
            materials(&engine),
            2,
            "the body's own threshold painted the stroke"
        );
    }

    #[test]
    fn the_bodys_signal_reaches_the_published_axis() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let handle = <PanelAxes as AxesGroup>::handle(&PanelAxes::default());
        let minted = handle.clone();
        let root: Element = cx.enter_keyed("panel", || PanelProps::props().axes(minted).build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(400)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(!handle.has("open"), "the body starts closed");
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(
            handle.has("open"),
            "the press flipped the body's signal onto the axis"
        );
    }

    #[test]
    fn an_exposed_signal_drives_a_callers_paint() {
        HOST_RUNS.store(0, Ordering::SeqCst);
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || HostProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(400)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();

        assert_eq!(materials(&engine), 1, "only the panel's own square paints");
        let built = HOST_RUNS.load(Ordering::SeqCst);

        // Press the square: the body's signal flips, the published axis follows it, and the
        // caller's `if @open` arm resolves without the caller's body running again.
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            materials(&engine),
            2,
            "the caller's fill applied through the exposed axis"
        );
        assert_eq!(
            HOST_RUNS.load(Ordering::SeqCst),
            built,
            "a published source is read, not a reason to rebuild the caller"
        );
    }
}
