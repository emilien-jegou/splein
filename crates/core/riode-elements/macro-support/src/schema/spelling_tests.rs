// Responsibility: The separator rule's own tests — the spelling an underscored attribute should have used.

use super::kebab_spelling;

/// A flat attribute name resolves to the same prop in snake and in kebab today, so the suggestion
/// has to be the taught shape and nothing else: the name keeps its own head.
#[test]
fn a_flat_name_is_one_word_of_kebab() {
    for (written, taught) in [
        ("clip_x", "clip-x"),
        ("is_overlay", "is-overlay"),
        ("scroll_offset_x", "scroll-offset-x"),
        ("thumb_fill", "thumb-fill"),
        ("on_scroll", "on-scroll"),
    ] {
        assert_eq!(
            kebab_spelling(written).as_deref(),
            Some(taught),
            "`{written}` is written `{taught}`"
        );
    }
}

/// A name the author wrote with a colon already has a namespace, so the suggestion keeps it — and
/// only the member is re-spelled.
#[test]
fn a_namespaced_member_is_one_word_of_kebab_after_its_colon() {
    for (written, taught) in [
        ("on:pointer_down", "on:pointer-down"),
        ("on:key_up", "on:key-up"),
        ("text:font_family", "text:font-family"),
    ] {
        assert_eq!(kebab_spelling(written).as_deref(), Some(taught));
    }
}

/// A flat `on_click` is *not* a namespaced spelling: nothing at the call site knows a namespace it
/// did not write, so the suggestion is `on-click` — the prop's own name — and the namespaced form is
/// a different question for the component's declaration to answer.
#[test]
fn a_flat_name_never_becomes_a_namespace() {
    assert_eq!(kebab_spelling("on_click").as_deref(), Some("on-click"));
    assert_eq!(kebab_spelling("on_dismiss").as_deref(), Some("on-dismiss"));
}

/// The names that are already right are not touched: this refuses a spelling, it does not police a
/// key that has none.
#[test]
fn a_kebab_name_and_a_bare_word_pass() {
    for name in ["clip-x", "on:pointer-down", "w", "fill", "bind-ref", "text:color"] {
        assert_eq!(kebab_spelling(name), None, "`{name}` is already written");
    }
}
