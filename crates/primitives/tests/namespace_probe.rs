// Responsibility: A component that owns a namespace — the record it declares, the call site that
// writes `on:click` against it, and the same record served under another name.

//! A namespace is not the engine's private vocabulary. `on:` happens to be the events a box listens
//! to, but the rule is general: an attribute name splits at its colon, and the namespace owns the
//! members it accepts. So a component declares a record
//! (`#[props(default_ns = "on")] struct Listener { click, … }`), takes it whole
//! (`#[prop(expand)] on: Listener`), and a caller writes `on:click` against *that component* the same way
//! it writes it against a box — the member list is resolved inside the component, so nothing at the
//! call site has to know it.
//!
//! Three things are pinned here:
//!
//! - the namespace answers its members, and the handler reaches the box the component forwards to;
//! - a member the record declares but nobody listens to is simply empty, so a component need not
//!   wire every event it accepts;
//! - `#[prop(expand, ns = "onv2")]` serves the same record under another name, which is one type and two
//!   names rather than two records kept in step.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::input::{ClickInfo, Handler, PointerEvent};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::{view, Props};

mod probe {
    use super::*;

    /// The events a `Chip` owns: one member per event, the shape the node stores handlers in.
    #[derive(Clone, Props)]
    #[props(default_ns = "on")]
    struct Listener {
        click: Option<Handler<ClickInfo>>,
        pointer_down: Option<Handler<PointerEvent>>,
    }

    /// A pressable surface that owns a namespace: the caller writes `on:click`, `on:pointer-down`,
    /// and the component decides which of them its box listens to.
    #[component]
    fn Chip(#[prop(expand)] on: Listener, label: &'static str) -> impl IntoElement {
        let clicks = Rc::clone(&PRESSES.with(|presses| presses.clone()));
        let click = on.click.clone();
        let down = on.pointer_down.clone();
        view! {
            <g
                w=120.0
                h=40.0
                on:click={move |info: &ClickInfo| {
                    if let Some(handler) = &click {
                        handler.invoke(info);
                    }
                    clicks.set(clicks.get() + 1);
                }}
                on:pointer-down={move |event: &PointerEvent| {
                    if let Some(handler) = &down {
                        handler.invoke(event);
                    }
                }}
            >
                <text fs=12>{label}</text>
            </g>
        }
    }

    /// The same record, served under another name: one type, two namespaces, one member list.
    #[component]
    fn Card(#[prop(expand, ns = "onv2")] on: Listener, label: &'static str) -> impl IntoElement {
        let click = on.click.clone();
        view! {
            <g w=120.0 h=40.0 on:click={move |info: &ClickInfo| {
                if let Some(handler) = &click {
                    handler.invoke(info);
                }
            }}>
                <text fs=12>{label}</text>
            </g>
        }
    }

    thread_local! {
        /// How many clicks reached a `Chip`'s own box.
        static PRESSES: Rc<std::cell::Cell<u32>> = Rc::new(std::cell::Cell::new(0));
    }

    /// Mounts `build`, then presses once inside the box.
    fn pressed(build: impl FnOnce() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("probe", build);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_move(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_down(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// The call site wrote `on:click`, and the component's box ran the closure it was handed.
    #[test]
    fn a_namespaced_attribute_reaches_the_record_the_component_owns() {
        let fired = Rc::new(std::cell::Cell::new(0));
        let handler = Rc::clone(&fired);
        let _engine = pressed(move || {
            let handler = Rc::clone(&handler);
            view! {
                <Chip label="press" on:click={move |_: &ClickInfo| handler.set(handler.get() + 1)} />
            }
            .into_element()
        });

        assert_eq!(
            fired.get(),
            1,
            "`on:click` reached the record's click member"
        );
        let presses = PRESSES.with(Rc::clone);
        assert_eq!(
            presses.get(),
            1,
            "and the component's own box saw the click"
        );
    }

    /// Accepting an event and listening for it are different things: a member the caller never
    /// wrote stays empty, and the box the component forwards to runs without it.
    #[test]
    fn a_member_the_caller_left_out_stays_empty() {
        let fired = Rc::new(std::cell::Cell::new(0));
        let handler = Rc::clone(&fired);
        let _engine = pressed(move || {
            let handler = Rc::clone(&handler);
            view! {
                <Chip label="press" on:click={move |_: &ClickInfo| handler.set(handler.get() + 1)} />
            }
            .into_element()
        });

        assert_eq!(fired.get(), 1, "the click member ran");
        let presses = PRESSES.with(Rc::clone);
        assert_eq!(
            presses.get(),
            1,
            "and the empty pointer-down member cost nothing"
        );
    }

    /// `#[prop(expand, ns = "onv2")]` serves the record under another name — the same members, resolved
    /// against the same declaration.
    #[test]
    fn a_renamed_namespace_serves_the_same_record() {
        let fired = Rc::new(std::cell::Cell::new(0));
        let handler = Rc::clone(&fired);
        let _engine = pressed(move || {
            let handler = Rc::clone(&handler);
            view! {
                <Card label="legacy" onv2:click={move |_: &ClickInfo| handler.set(handler.get() + 1)} />
            }
            .into_element()
        });

        assert_eq!(
            fired.get(),
            1,
            "`onv2:click` reached the record's click member"
        );
    }

    /// The record publishes what only it knows: which namespace its members belong to, and their
    /// names in declaration order.
    ///
    /// A component's expansion is in another crate and cannot read a record's fields, so the check
    /// that one member is declared once has to compare two published lists — the arguments' and this
    /// one. Without the consts, that mistake is only visible as a member that silently does nothing.
    #[test]
    fn a_record_publishes_its_namespace_and_its_members() {
        assert_eq!(Listener::NS, Some("on"));
        assert_eq!(
            Listener::MEMBERS,
            ["click", "pointer_down"],
            "the field order is the published order"
        );
    }
}
