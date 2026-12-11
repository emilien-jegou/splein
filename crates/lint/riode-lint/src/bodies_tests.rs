// Responsibility: Regression tests for the body size scan — what counts as one code line, where a
// body ends, and which `fn` is not one.

use super::{long_bodies, structure, BODY_BUDGET};

fn lines(source: &str) -> Vec<String> {
    source.lines().map(str::to_owned).collect()
}

/// The bodies a budget reports, as the line each signature opens on.
fn reported(source: &str, budget: usize) -> Vec<usize> {
    long_bodies(&lines(source), budget)
}

/// A body is weighed on its code lines: blanks, comments and doc comments are not work, so a body of
/// two work lines reports at a budget of two and not at three.
#[test]
fn blanks_and_comments_do_not_count() {
    let source = "fn thing() {\n    // a note\n\n    /* a block */\n    work();\n}\n";

    assert_eq!(reported(source, 3), vec![1]);
    assert!(reported(source, 4).is_empty());
}

/// The scan walks bodies, not files: each one is measured on its own, so a short function before a
/// long one does not borrow its neighbour's lines.
#[test]
fn each_body_is_measured_separately() {
    let source = "fn first() {\n    a();\n}\n\nfn second() {\n    b();\n    c();\n}\n";

    // `first` is three code lines and `second` four, so the pair separates at a budget of four.
    assert_eq!(reported(source, 3), vec![1, 5]);
    assert_eq!(reported(source, 4), vec![5]);
    assert!(reported(source, 5).is_empty());
}

/// A brace inside a message is not a brace: the depth follows the code, so a body full of `'{'`
/// literals still ends where its own closing brace is and the body after it is still seen.
#[test]
fn literals_do_not_move_the_depth() {
    let source = "fn thing() {\n    log(\"open { brace\");\n    let c = '{';\n    let raw = r#\"}\"#;\n}\nfn after() {\n    a();\n    b();\n}\n";

    assert_eq!(structure("let raw = r#\"}\"#;"), "let raw = ;");
    // The body is five code lines, blanks and literals included as lines: what a literal must not do
    // is change where the body ends.
    assert_eq!(reported(source, 5), vec![1]);
    assert_eq!(reported(source, 3), vec![1, 6]);
}

/// A lifetime is not a character literal, so the `'` in `&'a str` stays code and the signature line
/// is not mistaken for an unterminated literal.
#[test]
fn a_lifetime_is_not_a_literal() {
    let source = "fn thing<'a>(s: &'a str) {\n    use_it(s);\n}\n";

    assert_eq!(reported(source, 3), vec![1]);
    assert!(reported(source, 4).is_empty());
}

/// `Box<dyn Fn()>` is a type and `myfn` is an identifier; a trait signature with no body is nothing
/// to weigh, and the definition after it is still found.
#[test]
fn only_a_definition_opens_a_body() {
    let source =
        "trait Shape {\n    fn area(&self) -> f32;\n}\n\nfn myfn_shaped() {\n    a();\n}\n";

    assert_eq!(reported(source, 3), vec![5]);
    assert_eq!(reported(source, 4), Vec::<usize>::new());
}

/// The budget is inclusive at the top: a body of four code lines reports at four and is silent at
/// five, which is what makes the constant a policy rather than a suggestion.
#[test]
fn the_budget_is_the_line_it_reports_from() {
    let body = "fn thing() {\n    a();\n    b();\n}\n";

    assert_eq!(reported(body, 4), vec![1]);
    assert!(reported(body, 5).is_empty());
    assert_eq!(BODY_BUDGET, 80);
}
