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
use riode_core::foundation::Sizing;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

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
            <g @=axes w=100.0 h=100.0>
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

    /// A value that mentions an axis is live: `w={@progress * 300.0}` cannot be a snapshot, or it
    /// would freeze at build time and look identical at the call site. The pass wraps the whole
    /// expression, so the box's width follows the child's own axis.
    #[axes]
    pub struct TrackAxes {
        progress: f32,
    }

    #[component]
    fn Track(#[axe(group)] axes: TrackAxes) -> impl IntoElement {
        let progress = use_signal(0.0_f32);
        expose!(progress = progress);
        let grow = progress;
        view! {
            <g
                key={"track"}
                @=axes

                w={@progress * 300.0 + 40.0}
                h=20.0
                fill=0x333333
                on:click={move |_| grow.set(1.0)}
            />
        }
    }

    /// A host box: the root of an engine is laid out with the window's own tight constraints, so
    /// the box whose width the axis drives has to sit inside one.
    #[component]
    fn Ruler() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Track />
            </g>
        }
    }

    #[test]
    fn a_value_that_reads_an_axis_is_live() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("ruler", || RulerProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let width = |engine: &Engine| {
            engine
                .rect("track")
                .expect("the track box is laid out")
                .width
        };
        assert_eq!(width(&engine), 40.0, "`0 * 300 + 40` before the press");

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            width(&engine),
            340.0,
            "the width followed the axis instead of freezing at build time"
        );
    }

    /// The same read at a *call site*: `w={@progress * 300.0}` is the spelling a page shows, and the
    /// prop it lands on is the component's own (`Prop<Sizing>`), so the live value crosses the
    /// component boundary rather than staying inside the body.
    #[component]
    fn Frame(#[axe(group)] axes: TrackAxes, w: Prop<Sizing>) -> impl IntoElement {
        let progress = use_signal(0.0_f32);
        expose!(progress = progress);
        let grow = progress;
        view! {
            <g
                key={"frame"}
                @=axes

                w={w}
                h=20.0
                fill=0x333333
                on:click={move |_| grow.set(1.0)}
            />
        }
    }

    #[component]
    fn Sheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Frame w={@progress * 300.0 + 40.0} />
            </g>
        }
    }

    #[test]
    fn a_call_site_value_reads_the_childs_axis_live() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("sheet", || SheetProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let width = |engine: &Engine| engine.rect("frame").expect("laid out").width;
        assert_eq!(width(&engine), 40.0, "`0 * 300 + 40` before the press");

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(width(&engine), 340.0, "the caller's prop followed the axis");
    }

    /// An override is checked against the declaration: `@progress={0.5}` writes a *number* where a
    /// bit was the only thing an override could write. The body's own arm is what proves the write
    /// reached the instance's axis, and typed — the box widens across `0.4` and not below it.
    #[component]
    fn Dial(#[axe(group)] axes: TrackAxes) -> impl IntoElement {
        view! {
            <g
                key={"dial"}
                @=axes

                w=100.0
                h=20.0
                fill=0x333333
                if @progress >= 0.4 { w=200.0 }
            />
        }
    }

    fn dial_width(override_value: f32) -> f32 {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || {
            view! {
                <g w=600.0 h=200.0>
                    <Dial @progress={override_value} />
                </g>
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.rect("dial").expect("laid out").width
    }

    #[test]
    fn an_override_takes_the_declared_type() {
        assert_eq!(dial_width(0.5), 200.0, "0.5 is past 0.4");
        assert_eq!(dial_width(0.1), 100.0, "0.1 is not");
    }

    #[derive(Clone, PartialEq)]
    pub(crate) enum Flavor {
        Narrow,
        Wide,
    }

    #[derive(Clone)]
    pub(crate) struct Item {
        pub kind: Flavor,
        pub width: f32,
    }

    /// A struct axis: `@item` reads the whole value, and everything after it is Rust — a field, a
    /// comparison against an enum, a number in a size. No dotted axis names, no per-field grammar.
    #[axes]
    pub struct RowAxes {
        item: Item,
    }

    #[component]
    fn Row(#[axe(group)] axes: RowAxes) -> impl IntoElement {
        let item = use_signal(Item {
            kind: Flavor::Narrow,
            width: 30.0,
        });
        expose!(item = item);
        let swap = item;
        view! {
            <g
                key={"row"}
                @=axes

                w={@item.width}
                h=20.0
                fill=0x333333
                if @item.kind == Flavor::Wide { h=40.0 }
                on:click={move |_| swap.set(Item { kind: Flavor::Wide, width: 120.0 })}
            />
        }
    }

    #[component]
    fn Column() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Row />
            </g>
        }
    }

    #[test]
    fn a_struct_axis_reads_a_field_and_compares_an_enum() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("column", || ColumnProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let box_of = |engine: &Engine| engine.rect("row").expect("laid out");
        assert_eq!(box_of(&engine).width, 30.0, "the field, not the struct");
        assert_eq!(box_of(&engine).height, 20.0, "narrow is 20 high");

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(box_of(&engine).width, 120.0, "the new field value");
        assert_eq!(
            box_of(&engine).height,
            40.0,
            "`@item.kind == Flavor::Wide` compared the enum"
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
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(200)
            .call();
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
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(400)
            .call();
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
