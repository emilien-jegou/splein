// Responsibility: Regression tests for the best-practice rules — what a shorthand site is, what
// the arity rule counts, and what the config can deny.

use super::fixture::Fixture;
use crate::policy::{counts, hint};

const SHORTHAND_SITE: &str =
    "fn build() {\n    let t = Transition::from_str(\"spring:snappy\");\n}\n";

#[test]
fn a_literal_parse_is_a_shorthand_site() {
    let fixture = Fixture::new(&[("crates/app/src/lib.rs", SHORTHAND_SITE)]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:shorthand-transition".to_string()]
    );
}

/// The rule is about *literals*: a config value or a variable is not knowable
/// while compiling, so the run-time parse is the only spelling there is.
#[test]
fn a_variable_parse_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build(word: &str) {\n    let t = Transition::from_str(word);\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// One finding per site, each carrying its own line, so a baseline and a
/// `--report` line point at the code.
#[test]
fn each_site_is_reported_once_at_its_own_line() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let a = Shadow::from_str(\"0 8 24 #000\");\n    let b = Shadow::from_str(\"0 2 4 #000\");\n}\n",
    )]);

    let findings = fixture.findings();

    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0].1, "crates/app/src/lib.rs:2");
    assert_eq!(findings[1].1, "crates/app/src/lib.rs:3");
}

/// A test file is the developer's own code: it is not held to the framework's
/// preferred spellings (and it is where a fixture legitimately builds the
/// run-time form to pin its behaviour).
#[test]
fn test_sources_are_out_of_scope() {
    let fixture = Fixture::new(&[
        ("crates/app/src/lib_tests.rs", SHORTHAND_SITE),
        ("crates/app/tests/render.rs", SHORTHAND_SITE),
    ]);

    assert!(fixture.findings().is_empty());
}

#[test]
fn a_public_function_wider_than_three_parameters_is_reported() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "pub fn wide(a: f32, b: f32, c: f32, d: f32) {}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:shorthand-arity".to_string()]
    );
}

/// The receiver is not an argument, and a generic or array parameter counts
/// once: `.chain()` on `self` is the shape the rule is steering towards.
#[test]
fn the_receiver_and_wrapped_types_do_not_earn_an_extra_parameter() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "impl Widget {\n    pub fn with(&mut self, a: impl Into<String>, b: [f32; 4]) -> Self {\n        self\n    }\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A signature may wrap, and the count still holds.
#[test]
fn a_wrapped_signature_is_counted_across_lines() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "pub fn wide(\n    a: f32,\n    b: f32,\n    c: f32,\n    d: f32,\n) {}\n",
    )]);

    assert_eq!(fixture.findings()[0].1, "crates/app/src/lib.rs:1");
}

/// The engine glides a moved box by itself, so the hand-wired hook is stale.
#[test]
fn the_manual_layout_wiring_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let r = use_ref();\n    let (t, _h) = use_layout(r.clone(), Spring::snappy());\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:manual-layout-motion".to_string()]
    );
}

/// The deliberate escape hatch: a shared-element hand-off samples the box itself, so it
/// is not the builtin layout motion and `manual-layout-motion` stays silent. (`use_flip`
/// and `use_follow` are silent *for this rule* too; they are `hook-subject` sites, which
/// is a different rule about spelling rather than about breathing room.)
#[test]
fn the_layout_escape_hatch_stays_silent() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let a = use_layout_id(\"card\");\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// Every rule names the spelling that replaces it, and the hint above it reads
/// as a sentence — `use <preferred> — <why>`.
#[test]
fn every_rule_names_the_spelling_that_replaces_it() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "pub fn wide(a: f32, b: f32, c: f32, d: f32) {\n    let t = Transition::from_str(\"spring:snappy\");\n}\n",
    )]);
    let findings = fixture.findings();

    let mut violations = crate::baseline::Violations::new();
    violations.extend(findings.iter().cloned());
    let counts = counts(&violations);
    assert_eq!(counts.values().sum::<usize>(), findings.len());
    for (check, _) in &findings {
        let hint = hint(check).expect("every practice has a hint");
        assert!(hint.starts_with("use "), "{hint}");
    }
}

/// No attribute grammar is a site any more: every one of them is parsed at
/// expansion, so the compiler is the gate and the rule would only be asking for
/// a longer spelling of the same check.
#[test]
fn an_attribute_literal_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn view() -> Element {\n    view! {\n        <g shadow=\"0 8 24\" transition=\"spring:snappy\" exit=\"opacity 0\" />\n    }\n}\n",
    )]);

    assert!(fixture.findings().is_empty(), "{:?}", fixture.findings());
}

/// A grammar that is parsed while compiling is not a site, however it is
/// spelled. `shadow="…"`, `fill="…"`, `stroke="…"` and `transition="…"` are
/// `LITERAL` props: their attribute literals fail the build on a typo, exactly
/// like the macro. Warning on them would ask for the longer spelling of a value
/// that is already checked.
#[test]
fn a_build_time_attribute_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn view() -> Element {\n    view! {\n        <g shadow=\"0 8 24 #00000066\" fill=\"#ff0000\" transition=\"spring:snappy\" />\n    }\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A field assignment and a binding are not attributes: `self.transition = …`
/// is code, not a `view!` attribute, and flagging it would make the rule
/// unusable.
#[test]
fn an_assignment_is_not_an_attribute_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build(mut self) -> Self {\n    self.transition = \"spring:snappy\";\n    let shadow = \"x\";\n    self\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// The anti-pattern the family exists for: two arguments whose meaning cannot
/// be read at the call site.
#[test]
fn two_opaque_arguments_in_one_call_are_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    controller.commit(None, None);\n    ring.shows(true, FocusMode::Keyboard, true);\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec![
            "practice:flag-argument".to_string(),
            "practice:flag-argument".to_string()
        ]
    );
}

/// One opaque argument is the ordinary case — an optional absent — and the
/// meaning is in the method name. The rule waits for the second.
#[test]
fn a_single_opaque_argument_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    set_paused(true);\n    controller.commit(None);\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A hook's fourth positional argument is the shape `roadmap/signatures.md`
/// replaces with a chain or a spec value.
#[test]
fn a_hook_with_more_than_three_positional_arguments_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let drag = use_drag(DragAxis::X, vec![], None, true);\n}\n",
    )]);

    let checks = fixture.checks();

    assert!(
        checks.contains(&"practice:shorthand-arity".to_string()),
        "{checks:?}"
    );
}

/// A plain function with the same shape is not a hook: the chain form the rule
/// recommends is a hook concept.
#[test]
fn a_plain_function_is_not_a_hook() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn build() {\n    let r = Rect::new(0.0, 0.0, 10.0, 10.0);\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A rule that cannot name its replacement is a rule that gets muted, so the
/// table is checked as a table — a new rule cannot ship with an empty hint.
#[test]
fn every_rule_in_the_table_names_its_replacement() {
    for practice in super::PRACTICES {
        let check = format!("practice:{}", practice.id);
        let hint = hint(&check).expect("a rule without a hint is a rule that gets muted");
        assert!(hint.starts_with("use "), "{}: {hint}", practice.id);
        assert!(!practice.why.is_empty(), "{}: no reason given", practice.id);
    }
}

/// The wrapper the DSL no longer needs: a `<text>` whose whole content is one
/// bare string should be the parent's own string child.
#[test]
fn a_text_wrapped_string_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn page() -> Element {\n    view! {\n        <col>\n            <text>\"123\"</text>\n        </col>\n    }\n}\n",
    )]);

    let findings = fixture.findings();

    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].0, "practice:text-child-shorthand");
    // The parent element — the one the author rewrites — not the block's first
    // line and not the wrapper's.
    assert_eq!(findings[0].1, "crates/app/src/lib.rs:3");
}

/// The preferred spelling is already the same tree without the wrapper.
#[test]
fn a_string_child_is_not_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn page() -> Element {\n    view! {\n        <col gap=6>\"123\"</col>\n    }\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A rendering is not an identity. The rule reports the bound and says which one
/// to write instead, because only the author can say whether the key is meant to
/// be the value — and every `fmt::Display` path is left alone, which is what an
/// impl looks like.
#[test]
fn a_display_bound_is_flagged_and_a_path_is_not() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "pub fn keyed<K: ToString>(key: K) -> String {\n    key.to_string()\n}\n\nimpl fmt::Display for Key {\n    fn fmt(&self, f: &mut Formatter<'_>) -> Result {\n        write!(f, \"{}\", self.0)\n    }\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:display-as-identity".to_string()]
    );
}

/// The escape is the point of the mechanism: a rule this blunt has to accept that
/// some bounds are about messages, and the comment is where that is written down.
#[test]
fn an_allowance_clears_a_practice_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "pub fn label<D: Display>(value: D) -> String { // riode-lint: allow(display-as-identity): a message, not a key\n    value.to_string()\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A body-length finding is escaped where a reader of the code would look for it: the signature line,
/// not the body, and the reason is required like every other allowance.
#[test]
fn an_allowance_on_the_signature_clears_a_long_body() {
    let body = "    work();\n".repeat(80);
    let allowed = format!(
        "fn big() {{ // riode-lint: allow(long-body): a dispatcher over generated arms\n{body}}}\n"
    );
    let denied = format!("fn big() {{\n{body}}}\n");
    let fixture = Fixture::new(&[("crates/app/src/lib.rs", allowed.as_str())]);
    let plain = Fixture::new(&[("crates/app/src/lib.rs", denied.as_str())]);

    assert_eq!(plain.checks(), vec!["practice:long-body".to_string()]);
    assert!(fixture.findings().is_empty());
}
