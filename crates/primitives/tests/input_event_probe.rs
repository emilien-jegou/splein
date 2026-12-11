// Responsibility: Proof that a run's edit callback is an ordinary event — `on:input`, a member of the
// `on` namespace — and that the flat spelling is gone.

//! The callback used to be spelled `on-input`, flat: the one event outside the namespace. That was
//! not a taste question — a flat event name resolves by name-mangling alone (`on-input` →
//! `on_input`), so it could never tell an author which events exist. `<text on:atup>` was a "no
//! method" error instead of the member list. It is a member now, with a payload (`InputInfo`).
//!
//! The behaviour — an edit tells the handler what the content is — is pinned where the edit happens:
//! `text::leaf::edit_tests::edits_report_the_new_content_to_the_input_handler`, which presses a key
//! on a real leaf and reads what the callback saw. What this file pins is the *spelling*, from a
//! view, because that is what the item was about.
//!
//! The semantics are why the item sat `[PENDING]`: this is a notification, not a filter. The edit
//! has landed and the key has been consumed before the callback runs, and an app handler that wants
//! the key first runs before the run writes at all — `PointerRouter::dispatch_key` walks the
//! handlers before the focused leaf and stops at the leaf only when it consumed. So there is nothing
//! here left to cancel, and the payload says what the field holds now.

use riode_core::dsl::IntoElement;
use riode_core::input::InputInfo;
use riode_primitives_macros::view;

/// The run's own door.
#[allow(dead_code)]
fn on_the_run(text: riode_core::reactive::Signal<String>) -> impl IntoElement {
    let mirror = text;
    view! {
        <text editable=true single-line=true on:input={move |edit: &InputInfo| mirror.set(edit.text.clone())}>
            "ab"
        </text>
    }
}

/// And the container has no door to it: a handler is not styling.
///
/// `text:` is "the runs I own", which is why it carries values — a fill, a size, a wrap. An event is
/// not a value: a handler belongs to the tag whose state it reads, so it is written on the `<text>`
/// itself. That refusal is pinned where the name resolves, as a macro test:
/// `primitives::attr::event_spelling_tests::the_text_namespace_carries_no_handler`. A container that
/// wants to expose a run's edit as its own event is a component with a prop (`riode-widgets`'
/// `Input`), not an attribute.

#[test]
fn the_payload_is_the_content_after_the_edit() {
    // The type is the whole claim: one field, the run's whole content, owned so a `'static` handler
    // can hold it.
    let info = InputInfo {
        text: "abc".to_string(),
    };
    assert_eq!(info.text, "abc");
}
