// Responsibility: The path-stroke grammar's tests — the clause tail, the refusals, and the fact that
// the parenthesised group survives tokenizing so `dash(4 2)` is one clause rather than two words.

use super::{clause, parse, Cap, Join};
use crate::colour::{Hex, Named, Spec as Colour};
use crate::{Bare, Measure};

fn stroke(input: &str) -> super::Spec {
    parse(input).expect("a stroke parses")
}

fn px(value: f32) -> Measure {
    Measure::parse(&value.to_string(), Bare::Pixels).expect("a bare number is a device unit")
}

/// The spelling that already worked still parses to the same two facts.
#[test]
fn a_width_and_a_colour_are_still_a_stroke() {
    let plain = stroke("2 #ff0000");
    assert_eq!(plain.width, px(2.0));
    assert_eq!(
        plain.colour,
        Colour::Hex(Hex {
            value: 0xFF0000,
            has_alpha: false,
        })
    );
    assert_eq!(plain.pattern(), &[] as &[f32], "no dashes is a solid stroke");
    assert_eq!(plain.offset, Measure::ZERO);
    assert_eq!(plain.cap, Cap::Butt);
}

/// `dash(4 2)` is four painted and two skipped, which is the whole feature: a dash the DSL could not
/// express before, on any tag.
#[test]
fn a_dash_pattern_is_one_parenthesised_clause() {
    let dashed = stroke("1 #fff dash(4 2)");
    assert_eq!(dashed.pattern(), &[4.0, 2.0]);
    // A four-span pattern is the ceiling, and it is stated rather than silently truncated.
    assert_eq!(stroke("1 dash(2 1 2 1)").pattern(), &[2.0, 1.0, 2.0, 1.0]);
}

/// The phase is a painted length, so a bare number is a device pixel — the rule every painted
/// property follows.
#[test]
fn an_offset_keeps_its_unit() {
    assert_eq!(stroke("1 #fff dash(4 2) offset(2)").offset, px(2.0));
    assert_eq!(stroke("1 #fff dash(4 2) offset(2pt)").offset.points(1.0), 2.0);
    assert!(stroke("1 #fff offset(2pt)").offset.is_device() == false);
}

/// `cap(round)` with a one-on/one-off pattern is a dotted rule, and that is the only spelling of one:
/// there is no `dotted` keyword, because a dot's diameter is its cap and a keyword could not say it.
#[test]
fn a_dotted_rule_is_a_round_cap_over_a_short_dash() {
    let dotted = stroke("1 #fff dash(1 2) cap(round)");
    assert_eq!(dotted.cap, Cap::Round);
    assert_eq!(dotted.pattern(), &[1.0, 2.0]);
    assert_eq!(stroke("1 cap(square)").cap, Cap::Square);
    assert_eq!(stroke("1 cap(butt)").cap, Cap::Butt);
    assert_eq!(stroke("1 cap()").cap, Cap::Butt, "a bare cap is the default");
}

/// A join is a clause like a cap, and `round` is the word a vendored icon set's corners want.
#[test]
fn a_join_names_how_a_corner_turns() {
    assert_eq!(stroke("1 #fff join(round)").join, Join::Round);
    assert_eq!(stroke("1 join(bevel)").join, Join::Bevel);
    assert_eq!(stroke("1 join(miter)").join, Join::Miter);
    assert_eq!(stroke("1").join, Join::Miter, "a stroke mitres unless it says otherwise");
    assert_eq!(stroke("1 join()").join, Join::Miter, "a bare join is the default");
    let refused = parse("1 join(fancy)").expect_err("not a join");
    assert!(refused.message().contains("`fancy`"), "{refused}");
}

/// The clauses are order-free, because each one is classified by its shape rather than by its
/// position.
#[test]
fn the_clauses_come_in_any_order() {
    let one = stroke("1 #fff cap(round) offset(2) dash(4 2)");
    let other = stroke("1 #fff dash(4 2) offset(2) cap(round)");
    assert_eq!(one, other);
}

/// Every refusal names what was wrong: the word, the clause list, or the span that was not a length.
#[test]
fn a_refusal_says_which_part_was_wrong() {
    let refused = parse("1 dash(4 zero)").expect_err("a dash span is a number");
    assert!(refused.message().contains("`zero`"), "{refused}");

    let refused = parse("1 dash(0 4)").expect_err("a zero span paints nothing");
    assert!(refused.message().contains("paints nothing"), "{refused}");

    let refused = parse("1 dash(2 1 2 1 2)").expect_err("five spans is too many");
    assert!(refused.message().contains("one to four"), "{refused}");

    let refused = parse("1 cap(blunt)").expect_err("not a cap");
    assert!(refused.message().contains("`blunt`"), "{refused}");

    let refused = parse("1 #fff #000").expect_err("one colour");
    assert!(refused.message().contains("one word too many"), "{refused}");

    let refused = parse("").expect_err("nothing");
    assert!(refused.message().contains("expected a stroke"), "{refused}");
}

/// One list of clause names, so a consumer that cannot honour them names the same three words the
/// parser accepts.
#[test]
fn the_clause_list_is_the_vocabulary() {
    assert_eq!(clause("dash(4 2)"), Some("dash"));
    assert_eq!(clause("offset(2)"), Some("offset"));
    assert_eq!(clause("cap(round)"), Some("cap"));
    assert_eq!(clause("join(round)"), Some("join"));
    assert_eq!(clause("edges(b)"), None, "edges is not this feature");
    assert_eq!(clause("1"), None);
    // The name is matched as a call, not as a prefix: `dashing` is not `dash`.
    assert_eq!(clause("dashing(4)"), None);
}

/// The colour words are the ones `fill` takes, because there is one colour grammar.
#[test]
fn a_colour_word_means_the_same_here() {
    assert_eq!(stroke("1 white").colour, Colour::Named(Named::White));
}
