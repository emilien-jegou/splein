// Responsibility: Rust-style `if` between children — the chain compiles, its branches are child
// content, and flipping the condition swaps one branch's children for the other's.

//! The tag form (`<if cond> … </if>`) is the spelling this replaces, so the claim is twofold: the
//! bare chain lowers to the *same* `IfNode` (one representation, not two) and a branch body is an
//! ordinary child list — several siblings, text beside elements, or nothing at all. The runtime half
//! is the part a compile check cannot reach: a branch that builds two children and a branch that
//! builds one have to leave the container with two and then one.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_elements_macros::view;

/// The compile claim: `else if`, an `else`, multiple siblings per body, and a body inside another
/// control chain. Nesting matters because each body re-enters the expansion with its own control
/// tables, so a nested chain is a table of its own, not a second copy of the outer one.
#[allow(dead_code)]
fn nested(open: Signal<bool>, pending: Signal<bool>) -> impl IntoElement {
    view! {
        <col>
            if open.get() {
                <text>"open"</text>
                <text>"…"</text>
            } else if pending.get() {
                if open.get() { <text>"racy"</text> }
            } else {
                <text>"shut"</text>
            }
        </col>
    }
}

/// The children the container ends up with, for one value of the flag.
fn child_count(open: bool) -> usize {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let flag = Signal::new(Rc::clone(&runtime), open);
    let root: Element = {
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("root", || {
            view! {
                <col w=240.0 h=120.0>
                    if flag.get() {
                        <text>"a"</text>
                        <text>"b"</text>
                    } else {
                        <text>"c"</text>
                    }
                </col>
            }
            .into_element()
        })
    };
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 240, 120);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.with_arena(|arena, root| arena.children(root).len())
}

/// A true condition builds its whole body; a false one builds the other branch's, and not both.
#[test]
fn a_chain_builds_one_branch_s_children() {
    assert_eq!(child_count(true), 2, "two siblings are two children");
    assert_eq!(child_count(false), 1, "the else branch is the other list");
}
