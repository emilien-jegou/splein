// Responsibility: The edges of child control flow — a component's children, Rust's own control flow
// in a braced position, hostile-looking identifiers, and text on both sides of a control.

//! These are the cases a control grammar can break without breaking its own happy path.
//!
//! A component takes its children as `Vec<Element>`, so a control expression in the call site's child
//! position has to survive a different seam than a container's own children do. A braced attribute or
//! child block is Rust's, and the prepass must never open a group to find that out. The generated
//! identifiers are the expansion's, so an author's `__riode_it` is still theirs. And a container's
//! text before and after a control is still the container's own child list, in order.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

/// What a `match` scrutinee can be, so the arms are Rust's patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Loading,
    Ready,
}

mod component_child {
    use super::*;

    /// A component takes its children as `Vec<Element>`, so a control expression in its child
    /// position must stay in the *caller's* child scope: it contributes rows to the component, not
    /// an argument, and it must not be forwarded as one.
    #[component]
    fn Card(children: Vec<Element>) -> impl IntoElement {
        view! {
            <col>
                <text>"card"</text>
                {children}
            </col>
        }
    }

    /// The compile claim: a chain, a match and a loop are all acceptable as a component's children.
    #[allow(dead_code)]
    fn carded(
        open: Signal<bool>,
        status: Signal<Status>,
        rows: Signal<Vec<u32>>,
    ) -> impl IntoElement {
        view! {
            <Card>
                if open.get() {
                    <text>"open"</text>
                } else {
                    <text>"shut"</text>
                }
                match status.get() {
                    Status::Loading => { <text>"…"</text> }
                    _ => { }
                }
                for _row in rows.get() key={|row: &u32| *row} {
                    <text>"row"</text>
                }
            </Card>
        }
    }

    /// And the runtime half: the card is built with the branch's child, not with an argument.
    #[test]
    fn a_control_child_of_a_component_builds_into_the_component() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let root: Element = {
            let cx = Cx::new(Rc::clone(&runtime));
            cx.enter_keyed("root", || {
                view! {
                    <Card>
                        if true { <text>"inner"</text> }
                    </Card>
                }
                .into_element()
            })
        };
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(240)
            .height(120)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let children = engine.with_arena(|arena, root| arena.children(root).len());
        assert_eq!(children, 2, "the label text and the branch's child");
    }
}

mod scanning_and_hygiene {
    use super::*;

    /// The prepass never opens a group, so Rust's own control flow stays Rust's in a *value*
    /// position: an `if` in a braced attribute, a block with statements, and a `format!` are the
    /// language's, not the DSL's.
    ///
    /// A braced `if` or `match` written as a `<text>` child is the one spelling that is refused —
    /// it is built once and frozen, and a string in a text cannot become a flow node — so the
    /// spelling a text takes is the closure, which the run reads on every frame. That refusal is
    /// pinned by `engine::tests`, and these two lines are the spellings it names.
    #[allow(dead_code)]
    fn rust_control_stays_rust(x: f32, wide: bool) -> impl IntoElement {
        view! {
            <col gap={ if wide { 8.0 } else { 4.0 } }>
                <text>{ move || if x > 0.0 { "pos" } else { "neg" } }</text>
                <text>{ move || match x as i32 { 0 => "zero", _ => "other" } }</text>
                <text>{ { let mut out = String::new(); for _ in 0..3 { out.push('x'); } out } }</text>
            </col>
        }
    }

    /// User names that read like the generated ones resolve as written: the expansion's temporaries
    /// live in their own closure, so `__riode_it` and `__riode_kids` in a body are the author's.
    #[allow(dead_code)]
    fn hostile_names(rows: Vec<u32>) -> impl IntoElement {
        let __riode_it = 1u32;
        let __riode_kids = 2u32;
        view! {
            <col>
                for row in rows key={|row: &u32| *row} {
                    <text>{format!("{__riode_it}{__riode_kids}{row}")}</text>
                }
            </col>
        }
    }

    /// A body's text touches the control on both sides: what sits before and after a chain is still
    /// the container's own children, in order.
    #[test]
    fn text_on_both_sides_of_a_chain_stays_the_containers() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let root: Element = {
            let cx = Cx::new(Rc::clone(&runtime));
            cx.enter_keyed("root", || {
                view! {
                    <col w=240.0 h=120.0>
                        "before"
                        if true { <text>"mid"</text> }
                        "after"
                    </col>
                }
                .into_element()
            })
        };
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(240)
            .height(120)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let children = engine.with_arena(|arena, root| arena.children(root).len());
        assert_eq!(
            children, 3,
            "the two runs and the branch's child, in that order"
        );
    }
}

mod conditional_children {
    use super::*;

    /// A component that shows its children only when a signal says so — the shape an author reaches
    /// for when they want a disclosure, and the one that decides whether `children` survives the body
    /// running more than once.
    #[component]
    fn Gate(children: Vec<Element>, open: Signal<bool>) -> impl IntoElement {
        view! {
            <col>
                if open.get() {
                    // `children` is moved into the branch body, and a branch is an `Fn` closure: it can
                    // run again, so the value has to be cloneable rather than consumed.
                    {children.clone()}
                }
            </col>
        }
    }

    /// The claim: a component's children can mount *later*, from a branch. The interesting part is not
    /// that it compiles — it is that the branch can be taken after the body already ran once, which is
    /// what a disclosure does when the user opens it.
    #[test]
    fn a_branch_can_mount_a_components_children_after_the_first_frame() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let open = cx.signal(false);
        let root: Element = cx.enter_keyed("root", || {
            view! {
                <Gate open={open}>
                    <text>"inside"</text>
                </Gate>
            }
            .into_element()
        });
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(240)
            .height(120)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            engine.with_arena(|arena, root| arena.children(root).len()),
            0,
            "closed: the branch contributes nothing"
        );

        open.set(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            engine.with_arena(|arena, root| arena.children(root).len()),
            1,
            "opened: the children the caller wrote are mounted by the branch"
        );
    }
}
