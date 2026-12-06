// Responsibility: Regression tests for the inline suppression — what counts as an allowance, which
// line it covers, and what it refuses to accept.

use super::Allowed;

fn lines(source: &str) -> Vec<String> {
    source.lines().map(str::to_string).collect()
}

/// The trailing form is the one a contributor actually writes: the comment sits
/// on the line that has to change.
#[test]
fn a_trailing_allowance_covers_its_own_line() {
    let allowed = Allowed::read(&lines("    let x = f().ok(); // riode-lint: allow(silenced-error): a probe\n"));

    assert!(allowed.permits(1, "silenced-error"));
}

/// Local by construction: the line after is a different decision.
#[test]
fn an_allowance_covers_nothing_else() {
    let allowed = Allowed::read(&lines(
        "// riode-lint: allow(unbounded-read): a file we opened\nfor line in reader.lines() {\n",
    ));

    assert!(allowed.permits(1, "unbounded-read"));
    assert!(!allowed.permits(2, "unbounded-read"));
}

/// The reason is the point: an escape with no argument is the silence a rule
/// exists to prevent.
#[test]
fn an_allowance_without_a_reason_is_not_one() {
    let allowed = Allowed::read(&lines("// riode-lint: allow(unbounded-read):\n"));

    assert!(!allowed.permits(1, "unbounded-read"));
}

#[test]
fn a_line_without_the_marker_is_not_one() {
    let allowed = Allowed::read(&lines(
        "// the bounded reader replaces this\n// riode-lint allow(unbounded-read): no parenthesis\n",
    ));

    assert!(!allowed.permits(1, "unbounded-read"));
    assert!(!allowed.permits(2, "unbounded-read"));
}

/// Several rules may share one comment, because one site is often one mistake
/// seen from two rules.
#[test]
fn a_list_names_every_rule_it_covers() {
    let allowed = Allowed::read(&lines(
        "// riode-lint: allow(a-rule, practice:b-rule): two readings, one site\n",
    ));

    assert!(allowed.permits(1, "a-rule"));
    assert!(allowed.permits(1, "b-rule"));
    assert!(!allowed.permits(1, "c-rule"));
}

/// The author writes the rule; the baseline stores a family key. Both name the
/// same rule, so the escape must not depend on which one was typed.
#[test]
fn a_rule_may_be_named_with_or_without_its_family_key() {
    let bare = Allowed::read(&lines("// riode-lint: allow(display-as-identity): a rendering\n"));
    let keyed = Allowed::read(&lines("// riode-lint: allow(practice:display-as-identity): a rendering\n"));

    assert!(bare.permits(1, "practice:display-as-identity"));
    assert!(keyed.permits(1, "display-as-identity"));
}
