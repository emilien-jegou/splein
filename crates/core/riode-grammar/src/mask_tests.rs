// Responsibility: The mask grammars' tests — the three shapes and their arities, the optional
// feathers, the three combinators, and the refusals that name the word to write.

use super::{parse, Op, Spec, Term};

fn term(input: &str) -> Term {
    parse(input).expect("a term parses").first
}

fn chain(input: &str) -> Spec {
    parse(input).expect("a chain parses")
}

#[test]
fn each_shape_parses_with_and_without_its_feather() {
    assert_eq!(
        term("box(24)"),
        Term::Box {
            radius: 24.0,
            feather: None
        }
    );
    assert_eq!(
        term("box(24, 8)"),
        Term::Box {
            radius: 24.0,
            feather: Some(8.0)
        }
    );
    assert_eq!(term("ellipse"), Term::Ellipse { feather: None });
    assert_eq!(
        term("ellipse(6)"),
        Term::Ellipse { feather: Some(6.0) }
    );
    assert_eq!(
        term("band(45, 40)"),
        Term::Band {
            angle: 45.0,
            width: 40.0,
            feather: None
        }
    );
    assert_eq!(
        term("band(45, 40, 2)"),
        Term::Band {
            angle: 45.0,
            width: 40.0,
            feather: Some(2.0)
        }
    );
}

#[test]
fn every_combinator_has_a_word_and_the_chain_keeps_its_order() {
    let spec = chain("box(4) minus band(45, 40) and ellipse plus box(2)");
    assert_eq!(spec.first, Term::Box { radius: 4.0, feather: None });
    assert_eq!(
        spec.rest
            .iter()
            .map(|(op, _)| *op)
            .collect::<Vec<_>>(),
        vec![Op::Subtract, Op::Intersect, Op::Union]
    );
    // The long spellings are the same three combinators.
    assert_eq!(chain("box(4) subtract ellipse").rest[0].0, Op::Subtract);
    assert_eq!(chain("box(4) intersect ellipse").rest[0].0, Op::Intersect);
    assert_eq!(chain("box(4) union ellipse").rest[0].0, Op::Union);
}

/// The arity is the grammar's, not a renderer's: `band` needs two numbers, `box` at least one.
#[test]
fn a_shape_refuses_an_arity_it_does_not_have() {
    let error = parse("band(45)").expect_err("band needs two numbers");
    assert!(error.message().contains("`band` takes 2 or 3 numbers"), "{error}");
    let error = parse("box()").expect_err("box needs a radius");
    assert!(error.message().contains("`box` takes 1 or 2 numbers"), "{error}");
    let error = parse("ellipse(1, 2)").expect_err("ellipse takes at most one");
    assert!(error.message().contains("`ellipse` takes 0 or 1"), "{error}");
    let error = parse("box(1, 2, 3)").expect_err("too many");
    assert!(error.message().contains("2 numbers"), "{error}");
}

#[test]
fn a_refusal_names_the_word_to_write() {
    let error = parse("blob(4)").expect_err("not a shape");
    assert!(error.message().contains("`box`, `ellipse`, or `band`"), "{error}");
    let error = parse("box(4) xor ellipse").expect_err("not a combinator");
    assert!(error.message().contains("`plus`, `minus`, or `and`"), "{error}");
    let error = parse("box(4").expect_err("unclosed list");
    assert!(error.message().contains("not closed"), "{error}");
    let error = parse("box(wide)").expect_err("not a number");
    assert!(error.message().contains("`wide` is not a number"), "{error}");
    assert!(parse("").is_err());
}
