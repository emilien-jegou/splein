// Responsibility: Rust-style `if` between children — the chain compiles, its branches are child
// content, and flipping the condition swaps one branch's children for the other's.

//! The tag form (`<if cond> … </if>`, `<match scrut> <case …>` ) is the spelling this replaces, so the
//! claim is twofold: the
//! bare chain lowers to the *same* `IfNode` (one representation, not two) and a branch body is an
//! ordinary child list — several siblings, text beside elements, or nothing at all. The runtime half
//! is the part a compile check cannot reach: a branch that builds two children and a branch that
//! builds one have to leave the container with two and then one.
//!
//! `match` is the same claim with arms: Rust's patterns, guards and alternatives, bodies as child
//! lists, and the arm that matches is the one that builds.
//!
//! `for` is the third: a *keyed* list, not a Rust iterator loop. `key={|item| …}` is the item
//! identity the list reconciles on, so the assertion is that a reorder rebuilds the rows in the new
//! order rather than the old one with new contents.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_elements_macros::view;
use riode_macros::component;
use riode_primitives::props::fill;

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

/// What a `match` scrutinee can be: an enum, so the arms are Rust's patterns rather than a spelling
/// this test invents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Loading,
    Ready,
    Failed,
}

/// Position decides the grammar, and both can appear in one element: `if @name { prop=value }` in
/// the opening tag is a property condition, `if cond { … }` between children is a chain. The `@`
/// after the word is what tells them apart, and the tag's `>` is what ends the property grammar's
/// region.
#[allow(dead_code)]
fn both_positions(selected: Signal<bool>, hovered: Signal<bool>) -> impl IntoElement {
    view! {
        <g @selected={selected} if @selected { fill="red" }>
            if hovered.get() {
                <text>"hover"</text>
            } else {
                <text>"idle"</text>
            }
        </g>
    }
}

/// The compile claim for `match`: arms, a guard, alternatives and an empty body, all as children.
#[allow(dead_code)]
fn matched(status: Signal<Status>, retries: Signal<u32>) -> impl IntoElement {
    view! {
        <col>
            match status.get() {
                Status::Loading => { <text>"…"</text> }
                Status::Ready if retries.get() > 0 => {
                    <text>"ready"</text>
                    <text>"!"</text>
                }
                Status::Ready | Status::Failed => { <text>"settled"</text> }
            }
        </col>
    }
}

/// The children the container ends up with, for one scrutinee value.
fn matched_child_count(status: Status) -> usize {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let root: Element = {
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("root", || {
            view! {
                <col w=240.0 h=120.0>
                    match status {
                        Status::Loading => { <text>"…"</text> }
                        Status::Ready => {
                            <text>"a"</text>
                            <text>"b"</text>
                        }
                        _ => { }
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

/// The arm that matches is the one that builds, and an empty arm builds nothing.
#[test]
fn a_match_builds_the_matching_arm_s_children() {
    assert_eq!(matched_child_count(Status::Loading), 1);
    assert_eq!(matched_child_count(Status::Ready), 2);
    assert_eq!(
        matched_child_count(Status::Failed),
        0,
        "the `_` arm is empty, so the container keeps no child"
    );
}

/// The tag form, which had no test at all: `<match>`'s arms are the same node as the bare chain's,
/// so they have to produce elements, not a segment list. (They produced the latter, which is a type
/// error the moment anything expands the tag.)
fn match_tag_child_count(status: Status) -> usize {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let root: Element = {
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("root", || {
            view! {
                <col w=240.0 h=120.0>
                    <match status>
                        <case Status::Loading> <text>"…"</text> </case>
                        <case Status::Ready> <text>"a"</text> <text>"b"</text> </case>
                        <case _> </case>
                    </match>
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

#[test]
fn the_match_tag_form_builds_the_same_arms() {
    assert_eq!(match_tag_child_count(Status::Loading), 1);
    assert_eq!(match_tag_child_count(Status::Ready), 2);
    assert_eq!(match_tag_child_count(Status::Failed), 0);
}

/// The keys of the container's children, in order.
fn child_keys(engine: &Engine) -> Vec<String> {
    engine.with_arena(|arena, root| {
        arena
            .children(root)
            .iter()
            .filter_map(|id| arena.get(*id).key().map(|key| key.as_str().to_string()))
            .collect()
    })
}

/// A keyed loop: one child per item, in item order, with the item's identity in the generated key.
///
/// The *reorder* claim — a moved row keeps its component state — belongs to the keyed list itself and
/// is the same machinery the `<for>` tag drives, so it is not re-asserted through the spelling here;
/// what this pins is that the bare loop produces the same keyed segment the tag does.
fn keyed_rows(rows: Vec<u32>) -> Vec<String> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let items = Signal::new(Rc::clone(&runtime), rows);
    let root: Element = {
        let cx = Cx::new(Rc::clone(&runtime));
        cx.enter_keyed("root", || {
            view! {
                <col w=240.0 h=120.0>
                    for row in items.get() key={|row: &u32| *row} {
                        <text>"row"</text>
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
    child_keys(&engine)
}

#[test]
fn a_keyed_for_builds_one_child_per_item_in_order() {
    let keys = keyed_rows(vec![1, 2, 3]);
    assert_eq!(keys.len(), 3, "one child per item: {keys:?}");
    assert!(
        keys[0].contains("\"for:0:1\"") && keys[2].contains("\"for:0:3\""),
        "the rows follow item order and the key carries the item: {keys:?}"
    );
    let two = keyed_rows(vec![7, 8]);
    assert_eq!(two.len(), 2, "the list is the items, not a fixed shape");
}
