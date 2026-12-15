// Responsibility: Mount-time proof of the field's structure — the editable run is always the press target, and the placeholder is an unreachable overlay only while the value is empty.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::field::input::InputProps;
use riode_primitives::field::text_area::TextAreaProps;
use riode_primitives::group::group;
use riode_primitives::{Input_attr, TextArea_attr};
use riode_primitives_macros::view;

/// What a text run in the field shows: its content and whether it edits.
struct TextNode {
    content: String,
    editable: bool,
}

/// Lays out a window whose root holds one field, built inside the mount
/// scope; returns every text run under the field's box, in document order.
fn mount(make_field: impl FnOnce() -> Element) -> Vec<TextNode> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || group().child(make_field()).into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(300)
        .height(60)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.with_arena(|arena, root| {
        let field_box = *arena
            .children(root)
            .first()
            .expect("the field's wrapper box is mounted");
        let mut found = Vec::new();
        collect_runs(arena, field_box, &mut found);
        found
    })
}

/// Depth-first walk over the field box's subtree for the text runs.
fn collect_runs(
    arena: &riode_core::tree::TreeArena,
    node: riode_core::tree::NodeId,
    out: &mut Vec<TextNode>,
) {
    for &child in arena.children(node).iter() {
        let node = arena.get(child);
        if let Some(content) = node.content() {
            let editable = node
                .kind
                .primitive()
                .is_some_and(|primitive| primitive.editable());
            out.push(TextNode { content, editable });
        }
        collect_runs(arena, child, out);
    }
}

#[test]
fn an_empty_field_mounts_the_run_and_the_placeholder() {
    let mounted = mount(|| view! { <Input placeholder={"Search".to_string()} /> }.into_element());
    let runs: Vec<&TextNode> = mounted.iter().filter(|n| n.editable).collect();
    assert_eq!(
        runs.len(),
        1,
        "exactly one field: the editable run, mounted even while empty"
    );
    assert_eq!(runs[0].content, "", "the run starts empty");
    let placeholder: Vec<&TextNode> = mounted.iter().filter(|n| !n.editable).collect();
    assert_eq!(
        placeholder.len(),
        1,
        "the placeholder shows while the value is empty"
    );
    assert_eq!(placeholder[0].content, "Search", "the placeholder's text");
}

#[test]
fn a_seeded_field_mounts_the_editable_run_without_the_placeholder() {
    let mounted = mount(|| view! { <Input value={"hello".to_string()} /> }.into_element());
    assert_eq!(
        mounted.iter().filter(|n| !n.editable).count(),
        0,
        "no placeholder was declared, and none is mounted"
    );
    assert_eq!(mounted.len(), 1);
    assert_eq!(mounted[0].content, "hello", "the seed content shows");
    assert!(mounted[0].editable, "the seeded field is the editable run");
}

#[test]
fn a_seeded_text_area_mounts_the_editable_run() {
    let mounted = mount(|| view! { <TextArea value={"hi".to_string()} /> }.into_element());
    assert_eq!(mounted.len(), 1);
    assert!(
        mounted[0].editable,
        "the seeded TextArea is the editable run"
    );
}
