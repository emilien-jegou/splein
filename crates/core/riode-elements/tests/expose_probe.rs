// Responsibility: Proof that `expose!` turns a body's own signal into an axis a caller can read.

//! A declared axis and a published source are the two halves of the same fact: the declaration says
//! `open` exists, `expose!(open = is_open)` says it is the body's signal. The caller then writes an
//! ordinary conditional — `if @open { tone=… }` — and the prop follows the signal without the
//! calling body running again.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
            <g @=axes when={props_when} w=100.0 h=100.0>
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


    #[test]
    fn the_bodys_signal_reaches_the_published_axis() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let handle = <PanelAxes as riode_core::dsl::axis::AxesGroup>::handle(&PanelAxes::default());
        let minted = handle.clone();
        let root: Element =
            cx.enter_keyed("panel", || PanelProps::props().axes(minted).build());
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 400);
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(!handle.has("open"), "the body starts closed");
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(handle.has("open"), "the press flipped the body's signal onto the axis");
    }

    #[test]
    fn an_exposed_signal_drives_a_callers_paint() {
        HOST_RUNS.store(0, Ordering::SeqCst);
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || HostProps::props().build());
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 400, 400);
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
