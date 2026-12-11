// Responsibility: Pins the hole split — one `format!` string, one parsed expression per hole, and
// the three shapes that are refused.

use super::split;
use proc_macro2::Span;
use syn::LitStr;

fn lit(value: &str) -> LitStr {
    LitStr::new(value, Span::call_site())
}

/// A hole-free literal is not a holed one: the grammar keeps its own parse and its own errors, and
/// nothing is formatted at run time.
#[test]
fn a_literal_without_a_hole_is_left_alone() {
    assert!(split("0 8 32 0 #00000060", &lit("0 8 32 0 #00000060"))
        .expect("no hole")
        .is_none());
}

/// The fixed text becomes a `format!` pattern and each hole becomes an argument, in the order they
/// appear — so `0 8 {blur} 0 #a` renders as `0 8 <blur> 0 #a` and parses as the shadow the author
/// meant.
#[test]
fn one_hole_becomes_one_argument() {
    let segments = split("0 8 {blur} 0 #00000040", &lit("0 8 {blur} 0 #00000040"))
        .expect("a hole splits")
        .expect("and is Some");
    assert_eq!(segments.format, "0 8 {} 0 #00000040");
    assert_eq!(segments.args.len(), 1);
    assert_eq!(segments.args[0].to_string(), "blur");
}

/// Two holes keep their order, and a hole may be any expression the scanner can carry — a method call
/// is the ordinary case, because the value a hole reads usually lives behind a handle.
#[test]
fn several_holes_keep_their_order() {
    let segments = split("0 8 {blur.get()} 0 {spread}", &lit("…"))
        .expect("holes split")
        .expect("and is Some");
    assert_eq!(segments.format, "0 8 {} 0 {}");
    assert_eq!(segments.args.len(), 2);
    assert_eq!(segments.args[0].to_string(), "blur . get ()");
    assert_eq!(segments.args[1].to_string(), "spread");
}

/// `{{` is an escaped brace, exactly as it is in a text node: the same scanner means the same thing
/// in a prop and in a child, and an escaped brace is not a hole.
#[test]
fn an_escaped_brace_is_not_a_hole() {
    assert!(
        split("0 8 {{literal}} 0", &lit("0 8 {{literal}} 0"))
            .expect("escapes are not holes")
            .is_none(),
        "a doubled brace is literal text, so the grammar keeps its macro-time parse"
    );
}

/// The three shapes a grammar hole cannot be: empty (nothing to read), carrying a format spec (the
/// grammar parses, it does not format), or holding something that is not an expression. Each is a
/// build error at the attribute, which is the whole reason the split is here and not at run time.
#[test]
fn empty_formatted_and_unparseable_holes_are_refused() {
    let value = lit("x");
    assert!(split("0 8 {} 0", &value).is_err(), "empty");
    assert!(split("0 {blur:.2} 0", &value).is_err(), "a format spec");
    assert!(split("0 {not an expr!!} 0", &value).is_err(), "not an expression");
}
