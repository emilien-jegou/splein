// Responsibility: Audit that `#[axe]` argument declarations generate the axis export
// a component tag's conditions will test against.

//! One declaration — `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }` carried by one
//! `#[axe(group)]` argument — must produce the component's `AXES` const and the `HasAxes` impl,
//! with the declaration order preserved for tools and the names resolved by name, not by index.
//! The vocabulary is open: `open` and `empty` are names an app declares, and only the engine's five
//! come from a constant.
//! Nothing in the build notices when an axis is dropped from a hand-written list, so this probe
//! names them: removing one is a test failure, not a silent narrowing of the DSL.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::{declares, HasAxes};
use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_macros::{axes, component};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct ButtonAxes {
        hovered: bool,
        pressed: bool,
    }

    #[component]
    fn Button(#[axe(group)] axes: ButtonAxes, label: String) -> impl IntoElement {
        view! {
            <row @=axes w=120.0 h=40.0 if @hovered { fill=0x27272A }>
                <text fs=13>{label}</text>
            </row>
        }
    }

    #[test]
    fn a_component_declares_its_axes_from_one_annotation() {
        let axes = Button::AXES;
        assert_eq!(axes.len(), 2, "the annotation is the whole vocabulary");
        for name in ["hovered", "pressed"] {
            assert!(declares(axes, name), "`<Button>` must declare `@{name}`");
        }
        assert!(
            !declares(axes, "disabled"),
            "an axis the component did not declare must not resolve"
        );
    }

    #[test]
    fn the_has_axes_impl_carries_the_same_list() {
        // Compared by name: a spec has no `PartialEq` of its own, because a declared default is a
        // constructor and a comparison that cannot see one would be a promise nobody can assert.
        let from_trait: Vec<&str> = <Button as HasAxes>::AXES.iter().map(|s| s.name).collect();
        let own: Vec<&str> = Button::AXES.iter().map(|s| s.name).collect();
        assert_eq!(from_trait, own);
        assert_eq!(from_trait, vec!["hovered", "pressed"]);
    }

    #[test]
    fn declaration_order_is_preserved_for_tools() {
        let axes = Button::AXES;
        assert_eq!(axes[0].name, "hovered");
        assert_eq!(axes[1].name, "pressed");
        assert_eq!(axes[0].kind, riode_core::dsl::axis::AxisKind::Momentary);
    }

    #[test]
    fn the_component_still_builds_under_the_annotation() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("button", || {
            let _el: Element = ButtonProps::props().label("go".to_string()).build();
        });
    }

    /// Counts the material stamps the compiled scene draws.
    struct MaterialProbe {
        materials: usize,
    }

    impl SceneSink for MaterialProbe {
        fn push_clip(&mut self, _clip: &PlacedClip) {}
        fn pop_clip(&mut self) {}
        fn material(&mut self, _m: &PlacedMaterial) {
            self.materials += 1;
        }
        fn glyphs(&mut self, _g: &PlacedGlyphs) {}
        fn image(&mut self, _i: &PlacedImage) {}
    }

    fn compiled_materials(engine: &Engine) -> usize {
        let mut probe = MaterialProbe { materials: 0 };
        for chunk in engine.scene().iter() {
            riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
        }
        probe.materials
    }

    #[test]
    fn one_mask_flows_from_the_builder_through_the_body_to_the_router() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));

        // Build the component the way a view does: the call site mints the mask,
        // the body shares it with its box (`@=axes`), the box's own
        // `if @hovered` arm reads it.
        let element = cx.enter_keyed("button", || {
            // The group is the declaration: its handle is what a body splats, so it is what the
            // call site mints — a bare `Axes::new()` declares nothing and could not be written.
            let handle =
                <ButtonAxes as riode_core::dsl::axis::AxesGroup>::handle(&ButtonAxes::default());
            let element = ButtonProps::props()
                .label("go".to_string())
                .axes(handle.clone())
                .build();
            (element, handle)
        });
        let (element, handle) = element;

        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(element)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();

        // Hover the button: the ROUTER writes the shared mask; the body's arm
        // re-resolves and the fill compiles.
        engine.queue_pointer_move(60.0, 20.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(
            handle.has("hovered"),
            "the router wrote the group's handle: builder, body, and node share it"
        );
        assert_eq!(
            compiled_materials(&engine),
            1,
            "the body's `if @hovered` fill resolved on the shared mask"
        );

        engine.queue_pointer_move(500.0, 500.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert!(!handle.has("hovered"), "unhover cleared the shared handle");
        assert_eq!(compiled_materials(&engine), 0, "the fill withdrew");
    }

    /// The vocabulary is the component's: `open` is not one of the engine's five names, and declaring it
    /// is the whole point — the component's body publishes it, or the call site overrides it. A closed
    /// list would have refused this declaration at the annotation.
    #[axes]
    pub struct PanelAxes {
        hovered: bool,
        open: bool,
    }

    #[component]
    fn Panel(#[axe(group)] axes: PanelAxes, tone: Option<u32>) -> impl IntoElement {
        view! {
            <g @=axes w=40 h=40>
                if tone.is_some() {
                    <g w="fill" h="fill" fill={tone.unwrap()} />
                }
            </g>
        }
    }

    #[test]
    fn an_app_named_axis_is_the_components_to_declare() {
        assert!(
            declares(Panel::AXES, "open"),
            "an app name is declared like a native one"
        );
        assert_eq!(Panel::AXES.len(), 2);
        let open = Panel::AXES
            .iter()
            .find(|spec| spec.name == "open")
            .expect("open");
        assert_eq!(
            open.kind,
            riode_core::dsl::axis::AxisKind::Momentary,
            "nothing in the engine writes an app name, so it is momentary"
        );

        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let element = cx.enter_keyed("panel", || {
            view! {
                <Panel @open={true} if @open { tone=0xFF0000 } />
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(element)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            compiled_materials(&engine),
            1,
            "an app-named axis carries a condition like any other"
        );
    }

    /// A host whose view writes a conditional arm on the component tag itself: the arm rides the
    /// surface wrapper onto `Button`'s own root node, so the body takes no part in it and cannot
    /// forget to.
    #[axes]
    pub struct HostAxes {
        hovered: bool,
    }

    #[component]
    fn Host(#[axe(group)] axes: HostAxes) -> impl IntoElement {
        view! {
            <g @=axes w=200 h=200>
                <Button label={"go".to_string()} if @hovered { fill=0x27272A } />
            </g>
        }
    }

    /// A component that publishes an axis and takes one of its own props: the call-site arm has to
    /// reach *that* prop, not a bag the box applies.
    #[axes]
    pub struct ChipAxes {
        hovered: bool,
    }

    #[component]
    fn Chip(#[axe(group)] axes: ChipAxes, tone: Option<u32>) -> impl IntoElement {
        // The prop is the only thing that makes the chip paint, so the scene count says whether the
        // call-site arm reached it.
        view! {
            <g @=axes w=40 h=40>
                if tone.is_some() {
                    <g w="fill" h="fill" fill={tone.unwrap()} />
                }
            </g>
        }
    }

    #[test]
    fn a_call_site_arm_reaches_the_components_own_prop() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));

        // The override writes the instance's `hovered`, the arm reads that same bit, and `tone` is
        // a prop of `Chip` — so the value reaches the body instead of a bag with no reader.
        let element = cx.enter_keyed("chip", || {
            view! {
                <Chip @hovered={true} if @hovered { tone=0xFF0000 } />
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(element)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            compiled_materials(&engine),
            1,
            "the arm set the component's own `tone`"
        );

        // The same tag with the bit clear: the prop is never written.
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let element = cx.enter_keyed("chip", || {
            view! {
                <Chip @hovered={false} if @hovered { tone=0xFF0000 } />
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(element)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            compiled_materials(&engine),
            0,
            "an arm whose condition is false writes nothing"
        );
    }

    #[test]
    fn a_call_site_arm_reaches_the_body_box_through_the_bag() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));

        let element = cx.enter_keyed("host", || HostProps::props().build());

        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(element)
            .width(200)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            compiled_materials(&engine),
            0,
            "no fill before the call-site arm's condition holds"
        );

        engine.queue_pointer_move(60.0, 20.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            compiled_materials(&engine),
            1,
            "the call-site arm's fill applied through the bag"
        );
    }
}
