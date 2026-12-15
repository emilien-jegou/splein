// Responsibility: Probe for `#[context]` — a component that declares the channel it needs, the body
// that runs once its provider is above it, and absence as a rendering answer rather than a panic.

//! A tag is a builder chain: `.build()` runs the body while the children are still being constructed,
//! so a body naming a context used to run before any provider above it existed. A component that
//! declares `#[context]` runs at reconcile instead — where the ancestor chain is live — and gets the
//! value, not a marker.
//!
//! Four claims. A declared channel is supplied by the provider above; the innermost provider is the
//! one that answers; `Option<T>` addresses the same channel and is `None` silently; and a *required*
//! channel that nothing provides renders nothing, files one incident and leaves the frame alone.
//! Every claim is observed through a recorder the payload carries, so what the *body* saw is what is
//! asserted — not what the tree happens to look like afterwards.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement, Provider, ProviderProps};
use riode_core::reactive::context::Data;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::incident::incidents;
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

type Seen = Rc<RefCell<Vec<u32>>>;

mod probe {
    use super::*;

    /// The channel's payload: the value, plus the recorder the probe reads afterwards. One channel
    /// per type, so this type *is* the channel.
    #[derive(Clone)]
    pub(super) struct Grant {
        pub(super) value: u32,
        pub(super) seen: Seen,
    }

    #[component]
    pub(super) fn ProvidedReader(#[context] grant: Grant) -> impl IntoElement {
        grant.seen.borrow_mut().push(grant.value);
        view! { <g w=40 h=10 /> }
    }

    /// Never mounted with a provider anywhere in this file, so its incident is its own.
    #[component]
    pub(super) fn UnwiredReader(#[context] grant: Grant) -> impl IntoElement {
        grant.seen.borrow_mut().push(grant.value);
        view! { <g w=40 h=10 /> }
    }

    /// The recorder is an ordinary prop alongside the declared channel, which is the shape a
    /// component with both kinds of argument has.
    #[component]
    pub(super) fn OptionalReader(#[context] grant: Option<Grant>, seen: Seen) -> impl IntoElement {
        seen.borrow_mut()
            .push(grant.map(|grant| grant.value).unwrap_or(0));
        view! { <g w=40 h=10 /> }
    }
}

use probe::{
    Grant, OptionalReader, OptionalReaderProps, ProvidedReader, ProvidedReaderProps, UnwiredReader,
    UnwiredReaderProps,
};
use riode_core::Provider_attr;

/// Whether an incident names this component. The registry is process-wide, so a sibling test's
/// incident can only be excluded by asking about *this* component by name.
fn filed_for(component: &str) -> bool {
    incidents()
        .iter()
        .any(|incident| incident.message.contains(component))
}

/// Mounts `build` under a fresh engine at 200×100 and runs one frame.
fn mounted(build: impl FnOnce(&Cx) -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The channel is the payload type, so the provider establishes it with no declaration in sight, and
/// the body reads the value — not a marker — while it builds.
#[test]
fn a_declared_channel_reaches_the_body() {
    let seen: Seen = Rc::new(RefCell::new(Vec::new()));
    let grant = Grant {
        value: 7,
        seen: Rc::clone(&seen),
    };
    let before = incidents().len();
    mounted(|_cx: &Cx| {
        IntoElement::into_element(view! {
            <Provider data={Data::held(grant)}>
                <ProvidedReader/>
            </Provider>
        })
    });
    assert_eq!(
        *seen.borrow(),
        vec![7],
        "the body ran with the provided value"
    );
    assert!(
        !filed_for("ProvidedReader"),
        "a provided channel is not an incident"
    );
}

/// The innermost provider is the one that answers, exactly as a marker's ancestor walk would.
#[test]
fn the_nearest_provider_is_the_one_that_answers() {
    let seen: Seen = Rc::new(RefCell::new(Vec::new()));
    let outer = Grant {
        value: 1,
        seen: Rc::clone(&seen),
    };
    let inner = Grant {
        value: 2,
        seen: Rc::clone(&seen),
    };
    mounted(|_cx: &Cx| {
        IntoElement::into_element(view! {
            <Provider data={Data::held(outer)}>
                <Provider data={Data::held(inner)}>
                    <ProvidedReader/>
                </Provider>
            </Provider>
        })
    });
    assert_eq!(*seen.borrow(), vec![2], "the innermost provider wins");
}

/// `Option<T>` addresses the same channel and absence is silent: the body still runs, with `None`,
/// and nothing is filed.
#[test]
fn an_optional_channel_is_none_without_a_word() {
    let seen: Seen = Rc::new(RefCell::new(Vec::new()));
    mounted(|_cx: &Cx| {
        IntoElement::into_element(view! { <OptionalReader seen={Rc::clone(&seen)}/> })
    });
    assert_eq!(
        *seen.borrow(),
        vec![0],
        "the optional body ran, with `None`"
    );
    assert!(
        !filed_for("OptionalReader"),
        "an absent optional channel is not an incident"
    );
}

/// A required channel that nothing provides is reported and skipped — the frame survives, and the
/// incident names the channel.
#[test]
fn a_missing_required_channel_renders_nothing_and_says_so() {
    mounted(|_cx: &Cx| IntoElement::into_element(view! { <UnwiredReader/> }));
    assert!(
        filed_for("UnwiredReader"),
        "a missing required channel is filed"
    );
    assert!(
        incidents()
            .iter()
            .any(|incident| incident.message.contains("UnwiredReader")
                && incident.message.contains("Grant")),
        "the incident names the component and the channel: {:?}",
        incidents().iter().map(|i| &i.message).collect::<Vec<_>>()
    );
}
