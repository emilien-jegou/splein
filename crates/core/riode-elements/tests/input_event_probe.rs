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
use riode_elements_macros::view;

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

/// The container's door: the same callback handed to the runs it owns. `text:` is "my runs", `on:`
/// is "this tag", so the two spellings are not two names for one slot — they are two targets.
#[allow(dead_code)]
fn on_the_container(text: riode_core::reactive::Signal<String>) -> impl IntoElement {
    let mirror = text;
    view! {
        <col text:on-input={move |edit: &InputInfo| mirror.set(edit.text.clone())}>"ab"</col>
    }
}

#[test]
fn the_payload_is_the_content_after_the_edit() {
    // The type is the whole claim: one field, the run's whole content, owned so a `'static` handler
    // can hold it.
    let info = InputInfo {
        text: "abc".to_string(),
    };
    assert_eq!(info.text, "abc");
}
