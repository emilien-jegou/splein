// Responsibility: A namespace answered twice at once — a record taken whole, and one member claimed
// by a prop beside it.

//! Two routes to one namespace, in one tag. A record (`#[prop(expand)] on: Events`) forwards the
//! vocabulary a component takes whole; a claim (`#[prop(ns = "on", name = "scroll")] on_scroll`)
//! declares one member that is the component's own callback, without a struct whose only purpose is
//! to be one field long.
//!
//! What is pinned here is that both arrive, and that an absent claim runs nothing. The collision — a
//! record that already declares the claimed member — is a `const` assert in the component's
//! expansion, so it fails a build rather than shadowing a member at run time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::input::event::PointerEvent;
use riode_core::input::{Callback, ClickInfo};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::{view, Props};

mod probe {
    use super::*;

    thread_local! {
        /// Whether the record's member reached the body.
        static RECORD: Cell<bool> = const { Cell::new(false) };
        /// Whether the claimed member reached the body.
        static CLAIMED: Cell<bool> = const { Cell::new(false) };
    }

    /// The vocabulary this component takes whole.
    #[derive(Props)]
    #[props(default_ns = "on")]
    pub(crate) struct Events {
        pub click: Callback<ClickInfo>,
    }

    /// One member of that vocabulary, claimed by a prop beside the record.
    #[component]
    pub(crate) fn Viewport(
        #[prop(expand)] on: Events,
        #[prop(ns = "on", name = "scroll")] on_scroll: Option<Callback<PointerEvent>>,
    ) -> impl IntoElement {
        RECORD.with(|slot| slot.set(on.click.is_some()));
        CLAIMED.with(|slot| slot.set(on_scroll.as_ref().is_some_and(Callback::is_some)));
        view! { <g w=120.0 h=40.0 /> }
    }

    fn mounted(build: impl FnOnce() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("probe", build);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(120)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// Both members, from one tag: the record's `click` and the claimed `scroll`.
    #[test]
    fn a_record_member_and_a_claimed_member_both_arrive() {
        let _engine = mounted(|| {
            view! {
                <Viewport
                    on:click={move |_: &ClickInfo| {}}
                    on:scroll={move |_: &PointerEvent| {}}
                />
            }
            .into_element()
        });

        assert!(
            RECORD.with(Cell::get),
            "the record's `click` member arrived"
        );
        assert!(
            CLAIMED.with(Cell::get),
            "the claimed `scroll` member arrived"
        );
    }

    /// A claim is not a required prop: a caller that declares the record alone still builds, and the
    /// absent claim runs nothing.
    #[test]
    fn an_absent_claim_is_nothing() {
        let _engine =
            mounted(|| view! { <Viewport on:click={move |_: &ClickInfo| {}} /> }.into_element());

        assert!(RECORD.with(Cell::get), "the record's member still arrived");
        assert!(!CLAIMED.with(Cell::get), "an absent claim runs nothing");
    }

    /// The record publishes the namespace the claim uses — which is what makes the collision between
    /// them checkable from another crate.
    #[test]
    fn the_record_publishes_the_namespace_the_claim_uses() {
        assert_eq!(Events::NS, Some("on"));
        assert_eq!(Events::MEMBERS, ["click"]);
    }
}
