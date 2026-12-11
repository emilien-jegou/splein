// Responsibility: Regression tests for the two prop-spelling rules — a value's braces say nothing,
// and an event name is kebab-case.

use super::fixture::Fixture;

/// The two prop-spelling rules: a value's braces say nothing, and an event name
/// is kebab-case.
#[test]
fn a_braced_literal_is_reported_with_the_bare_spelling() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn page() -> Element {\n    view! {\n        <col gap={6}\n             p={10}>\"x\"</col>\n    }\n}\n",
    )]);

    let findings = fixture.findings();

    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].0, "practice:redundant-braces");
    assert_eq!(findings[0].1, "crates/app/src/lib.rs:3");
    assert_eq!(findings[1].1, "crates/app/src/lib.rs:4");
}

#[test]
fn an_underscored_event_name_is_reported_with_the_kebab_spelling() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn page() -> Element {\n    view! {\n        <g on:pointer_down={move |e: &PointerEvent| press(e)} />\n    }\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:prop-separator".to_string()]
    );
}

/// A block, a struct literal and an `if` keep their braces: dropping them would
/// change the value, so the rule would be wrong.
#[test]
fn a_block_and_a_struct_literal_keep_their_braces() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn page() -> Element {\n    view! {\n        <col w={ if wide { 1.0 } else { 2.0 }}>\n            <g ratio={ let half = 0.375; half } />\n            <g x={Point { a: 1.0 }} />\n        </col>\n    }\n}\n",
    )]);

    assert!(fixture.findings().is_empty(), "{:?}", fixture.findings());
}

/// The hook spelling rule: a hook whose subject is its first argument is a method on that
/// subject. It names the method form in its message, because a rule that cannot say what to
/// write instead is a rule that gets muted.
#[test]
fn a_hook_with_a_subject_is_reported_with_its_method_form() {
    for site in [
        "let t = use_transition(spec, raw);",
        "let y = use_spring(0.0);",
        "let shown = use_viewport_progress(&card);",
        "let (t, h) = use_flip(r, trigger, spring);",
    ] {
        let fixture = Fixture::new(&[(
            "crates/app/src/lib.rs",
            &format!("fn build() {{\n    {site}\n}}\n"),
        )]);

        assert_eq!(
            fixture.checks(),
            vec!["practice:hook-subject".to_string()],
            "{site}"
        );
    }
}

/// A hook with no subject keeps its name: there is no value to hang the method on.
#[test]
fn a_hook_without_a_subject_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let w = use_window_size();\n    let s = use_signal(0.0);\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}
