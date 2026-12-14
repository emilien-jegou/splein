// Responsibility: Protects root-node view lowering and its generated runtime paths.

use super::view_expand;
use proc_macro2::TokenStream as TokenStream2;
use std::str::FromStr;

#[test]
fn root_text_uses_the_shared_text_interpolation_lowering() {
    let input = TokenStream2::from_str("\"standalone text\"").unwrap();
    let rendered = view_expand(input).unwrap().to_string();
    // The path is read with its spacing removed: `to_string` puts a space between every token, and
    // how many it inserts is `proc-macro2`'s business, not this claim's. The string keeps its
    // spacing, because that is the value the author wrote.
    assert!(
        rendered
            .replace(' ', "")
            .contains("::riode::__contract::IntoElement"),
        "a root text node lowers through the shared text builder: {rendered}"
    );
    assert!(rendered.contains("\"standalone text\""));
    assert!(!rendered.contains("text_literal"));
}

#[test]
fn the_control_flow_tags_are_refused_with_the_rust_spelling() {
    // The tags were extractors that ran before the parser, so they never reached the element
    // lowering and had no reason to be named there. They reach it now, and the refusal has to say
    // what replaced each one: a parser that met `<if>` cold would tell the author that a component
    // type `if` does not exist, which is true about the wrong problem.
    for (input, named) in [
        (
            TokenStream2::from_str("<col><if open><text>\"a\"</text></if></col>").unwrap(),
            "`<if>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><match status><text>\"a\"</text></match></col>").unwrap(),
            "`<match>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><for rows><text>\"a\"</text></for></col>").unwrap(),
            "`<for>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><else></else></col>").unwrap(),
            "`<else>` is not a tag",
        ),
    ] {
        let error = view_expand(input).expect_err("the tag is refused");
        let message = error.to_string();
        assert!(message.contains(named), "{message}");
        assert!(
            message.contains("control flow is written as"),
            "the refusal names the replacement: {message}"
        );
    }
}

/// The literal table is keyed by **name**, not by tag.
///
/// `<Card axis="y">` used to hand the string over untouched and let the prop's own `From<&str>` parse
/// it at run time, so a component's vocabulary was whatever happened to implement `From`, and a
/// wrong word was a log line rather than a compile error. It now lowers through the same
/// `group::syntax::<name>::__prop!` an element does, which is what lets `<scroll>` become a component
/// without losing `axis="y"` — and what makes `scrollbar="auto"` one word in one place.
#[test]
fn a_component_reads_the_literal_table_by_name() {
    let rendered = view_expand(TokenStream2::from_str("<Card axis=\"y\" />").unwrap())
        .unwrap()
        .to_string()
        .replace(' ', "");
    assert!(
        rendered.contains("group::syntax::axis::__prop!") || rendered.contains("syntax::axis::__prop!"),
        "a component's `axis=\"y\"` was not parsed by the table: {rendered}"
    );
    // A value that is not a literal is still handed over: `axis={live}` is the setter's business.
    let rendered = view_expand(TokenStream2::from_str("<Card axis={live} />").unwrap())
        .unwrap()
        .to_string()
        .replace(' ', "");
    assert!(
        !rendered.contains("syntax::axis::__prop!"),
        "a non-literal was parsed by the table: {rendered}"
    );
}

/// `wrap` and the main-axis track list are two answers to "how is the main axis cut", so a tag carries
/// one of them.
///
/// `wrap` fills a line by measured size; `cols=3` on a `<row>` cuts it by stated count. Ranking the two
/// would make the loser a silent no-op, which is the CSS trap this refuses. The cross axis is a
/// different axis, so tracks across it sit beside a wrap along it.
#[test]
fn a_tag_partitions_its_main_axis_one_way() {
    for refused in [
        "<row wrap=\"auto\" cols=3><g /></row>",
        "<col rows=3 wrap=\"auto\"><g /></col>",
        "<row cols=3 if @hovered { wrap=\"auto\" }><g /></row>",
    ] {
        let error = view_expand(TokenStream2::from_str(refused).unwrap())
            .expect_err("two partitioning rules on one axis are refused");
        let message = error.to_string();
        assert!(
            message.contains("partitions its main axis one way"),
            "{refused}: {message}"
        );
    }
    for kept in [
        "<row wrap=\"auto\" rows=3><g /></row>",
        "<col wrap=\"auto\" cols=3><g /></col>",
    ] {
        if let Err(error) = view_expand(TokenStream2::from_str(kept).unwrap()) {
            panic!("cross-axis tracks coexist with wrapping: {kept}: {error}");
        }
    }
}

/// An inset is *placement*, so it needs a box that left the flow.
///
/// `layout/allocate_absolute.rs` is the only reader of the six coordinates: on a box in the flow the
/// value reaches nothing, the box lands where the flow put it, and the attribute becomes decoration
/// no compiler, test or screenshot contradicts. The macro can prove that from the tag alone, so it
/// says so instead of lowering the write.
#[test]
fn a_placement_coordinate_needs_a_box_out_of_the_flow() {
    for refused in [
        "<g left=10 />",
        "<row><g center-x=10 /></row>",
        "<g if @wide { bottom=8 } />",
    ] {
        let error = view_expand(TokenStream2::from_str(refused).unwrap())
            .expect_err("an inset on a box in the flow is refused");
        let message = error.to_string();
        assert!(
            message.contains("has left the flow"),
            "{refused}: {message}"
        );
    }
    // A mode only the runtime knows counts as placed: the refusal catches a fact, and a fact this
    // pass cannot establish is not one.
    for kept in [
        "<g absolute left=10 />",
        "<g position=\"absolute\" left=10 />",
        "<g position=\"fixed\" right=10 />",
        "<g absolute={on} top=10 />",
    ] {
        if let Err(error) = view_expand(TokenStream2::from_str(kept).unwrap()) {
            panic!("a placed box takes the coordinates: {kept}: {error}");
        }
    }
}

/// A region is placement too: it constrains where a box lands, so the box has to be landing itself.
///
/// `within` is read by the same pass as the six coordinates — a region is resolved against measured
/// geometry and then applied to a box the absolute pass is already positioning. On a box in the flow
/// there is no such pass, so the region would sit in the style record unread. The sentence differs
/// from the inset one on purpose: "a region is dead here" and "an inset is dead here" are different
/// mistakes, and the fix the author needs is the same `absolute` either way.
#[test]
fn a_region_needs_a_box_out_of_the_flow() {
    for refused in [
        "<g within={panel} />",
        "<row><g within={panel} /></row>",
        "<g if @wide { within={panel} } />",
    ] {
        let error = view_expand(TokenStream2::from_str(refused).unwrap())
            .expect_err("a region on a box in the flow is refused");
        let message = error.to_string();
        assert!(
            message.contains("keeps a box inside a region"),
            "{refused}: {message}"
        );
    }
    for kept in [
        "<g absolute within={panel} />",
        "<g position=\"fixed\" within={panel} />",
        "<g absolute={on} within={panel} />",
    ] {
        if let Err(error) = view_expand(TokenStream2::from_str(kept).unwrap()) {
            panic!("a placed box takes the region: {kept}: {error}");
        }
    }
}

/// One axis has one answer.
///
/// Two coordinates are the interesting case rather than the mistake — `left` + `right` is how a box
/// is given a width from two edges. A third coordinate, or a stated `w`/`h` beside the pair, leaves
/// the ladder picking one answer and dropping the author's other word without a word.
#[test]
fn one_axis_takes_one_answer() {
    for refused in [
        "<g absolute left=1 right=2 center-x=3 />",
        "<g absolute top=1 bottom=2 center-y=3 />",
        "<g absolute left=1 right=2 w=100 />",
        "<g absolute top=1 bottom=2 h=100 />",
    ] {
        let error = view_expand(TokenStream2::from_str(refused).unwrap())
            .expect_err("one axis takes one answer");
        let message = error.to_string();
        assert!(message.contains("drop one"), "{refused}: {message}");
    }
    // The cross axis is a different axis, and one coordinate plus a size is the ordinary pair.
    for kept in [
        "<g absolute left=1 right=2 />",
        "<g absolute left=1 w=100 />",
        "<g absolute left=1 right=2 top=3 bottom=4 />",
        "<g absolute center-x=1 center-y=2 w=100 h=100 />",
    ] {
        if let Err(error) = view_expand(TokenStream2::from_str(kept).unwrap()) {
            panic!("one answer per axis is legal: {kept}: {error}");
        }
    }
}

// A braced child is a value. Written around a branch it reads like a branch and freezes instead, and
// nothing downstream can tell: the arm chosen at mount type-checks, renders, and is simply the arm
// that stays. The refusal has to name the two spellings that are live — the unbraced flow node
// between a container's children, and the closure a `<text>` can read every frame.
//
// Probed through `view_expand`, so what is asserted is the error an author gets, not that a helper
// was called.
#[test]
fn a_braced_branch_is_refused_with_the_live_spelling() {
    for (input, kind) in [
        (r#"<col>{if open { "a" } else { "b" }}</col>"#, "if"),
        (r#"<col>{match status { _ => "a" }}</col>"#, "match"),
        (r#"<col>{for row in rows { "a" }}</col>"#, "for"),
    ] {
        let input = TokenStream2::from_str(input).unwrap();
        let error = view_expand(input).expect_err("a braced branch must not compile");
        let message = error.to_string();
        assert!(message.contains(kind), "the refusal must name the branch: {message}");
        assert!(
            message.contains("flow node"),
            "the refusal must offer the unbraced spelling: {message}"
        );
        assert!(
            message.contains("closure"),
            "the refusal must offer the `<text>` spelling: {message}"
        );
    }
}

#[test]
fn a_braced_value_is_still_a_splice() {
    // The other half of the rule: braces are how a value reaches a child, so a call, a field or a
    // plain expression stays legal. A refusal that also took these would have removed the spelling
    // it is recommending.
    for input in [
        r#"<col>{items}</col>"#,
        r#"<col>{format!("{}", count)}</col>"#,
        r#"<col>{children.into_iter().collect::<Vec<_>>()}</col>"#,
    ] {
        let tokens = TokenStream2::from_str(input).unwrap();
        assert!(
            view_expand(tokens).is_ok(),
            "a braced value must keep compiling: {input}"
        );
    }
}
