// Responsibility: Regression tests for the element-tree analysis — view blocks, opening tags, and
// the `<text>`-wrapped string the shorthand replaces.

use super::{redundant_brace_sites, snake_attribute_sites, text_child_sites, view_blocks};

fn lines(source: &str) -> Vec<String> {
    source.lines().map(str::to_owned).collect()
}

/// A tree nested over several lines is one block, and the block keeps its line
/// breaks so a match still names the line to edit.
#[test]
fn a_multi_line_tree_is_one_block_with_its_line_breaks() {
    let source = "fn page() {\n    view! {\n        <col>\n            <text>\"hi\"</text>\n        </col>\n    }\n}\n";

    let blocks = view_blocks(&lines(source));

    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].0, 2);
    assert!(blocks[0].1.matches('\n').count() > 3);
}

/// A braced attribute is ordinary Rust: its braces must not end the block.
#[test]
fn a_braced_attribute_does_not_end_the_block() {
    let source = "view! {\n    <g w={if big { 2.0 } else { 1.0 }}>\n        <text>\"x\"</text>\n    </g>\n}\n";

    let blocks = view_blocks(&lines(source));

    assert_eq!(blocks.len(), 1);
    assert!(blocks[0].1.contains("</g>"));
}

#[test]
fn a_text_child_of_a_container_is_a_site() {
    for parent in ["g", "col", "row"] {
        let tree = format!("<{parent}><text>\"123\"</text></{parent}>");
        assert_eq!(
            text_child_sites(&tree).len(),
            1,
            "{parent} should be a site"
        );
    }
}

/// The parent may carry attributes, and `<group` is not `<g`.
#[test]
fn attributes_and_longer_names_do_not_confuse_the_match() {
    assert_eq!(text_child_sites(r##"<col gap={6} p={10}><text fs={12}>"x"</text></col>"##).len(), 1);
    assert!(text_child_sites(r##"<group><text>"x"</text></group>"##).is_empty());
}

/// An event belongs to the element it is written on, so moving this child into
/// the parent's text shorthand would silently change its dispatch target.
#[test]
fn a_text_child_with_an_event_is_not_a_shorthand_site() {
    let tree = r##"<row><text on:input={handler}>"x"</text></row>"##;
    assert!(text_child_sites(tree).is_empty());
}

/// The preferred spelling, and a `<text>` that carries typography of its own but
/// is not the first child: neither is a site.
#[test]
fn a_string_child_and_a_later_text_are_not_sites() {
    assert!(text_child_sites(r##"<col>"123"</col>"##).is_empty());
    assert!(text_child_sites(r##"<col><g /><text>"123"</text></col>"##).is_empty());
}

/// A `>` inside an attribute expression is not the end of the tag.
#[test]
fn a_comparison_inside_an_attribute_does_not_close_the_tag() {
    let tree = r##"<g visible={count > 0}><text>"x"</text></g>"##;

    assert_eq!(text_child_sites(tree).len(), 1);
}

/// Siblings mean the wrapper is one run among several, and one parent run
/// cannot carry several sets of typography: not a site.
#[test]
fn a_text_among_siblings_is_not_a_site() {
    let tree = r##"<col><text fs={13} color="#f00">"a"</text><text fs={12}>"b"</text></col>"##;

    assert!(text_child_sites(tree).is_empty());
}

/// A self-closing `<text />` is not a string child at all.
#[test]
fn a_self_closing_text_is_not_a_site() {
    assert!(text_child_sites("<col><text /></col>").is_empty());
}

/// Control flow between the container and the run means the `<text>` is not the
/// container's child at all: it belongs to the `if` branch, the `for` row or the
/// `match` arm, and the container cannot take a string it does not directly hold.
#[test]
fn a_text_behind_control_flow_is_not_a_site() {
    for tree in [
        r##"<g>if show { <text>"123"</text> }</g>"##,
        r##"<col>if show { <text>"123"</text> }</col>"##,
        r##"<row>if a { b } <text>"x"</text></row>"##,
        r##"<col>for row in rows key={|r| r.id} { <text>"123"</text> }</col>"##,
        r##"<col>match k { _ => { <text>"x"</text> } }</col>"##,
        r##"<col>{label}<text>"x"</text></col>"##,
    ] {
        assert!(text_child_sites(tree).is_empty(), "should not be a site: {tree}");
    }
}

/// The other side of the same rule: a container that *is* the direct parent
/// stays a site, whatever wraps it.
#[test]
fn a_container_directly_inside_control_flow_is_still_a_site() {
    assert_eq!(
        text_child_sites(r##"if show { <g><text>"123"</text></g> }"##).len(),
        1
    );
    assert_eq!(text_child_sites(r##"<g><g><text>"x"</text></g></g>"##).len(), 1);
}


/// A literal or a path in braces is the same value as the bare spelling, so the
/// braces only make it look like a block.
#[test]
fn a_braced_literal_or_path_is_a_site() {
    for tree in [
        r##"<col gap={6} />"##,
        r##"<g w={400} />"##,
        r##"<g h={300.0} />"##,
        r##"<g m={-4} />"##,
        r##"<g absolute={true} />"##,
        r##"<g fill={"#101014"} />"##,
        r##"<g items={Align::Center} />"##,
        r##"<text letter={'a'} />"##,
    ] {
        assert_eq!(redundant_brace_sites(tree).len(), 1, "should be a site: {tree}");
    }
}

/// The shapes a view actually writes: a call, a method chain, an index and a field
/// access are one expression with no top-level whitespace, so the bare spelling is
/// the same tokens and the braces are decoration.
#[test]
fn a_braced_call_chain_index_or_field_is_a_site() {
    for tree in [
        r##"<g fill={Solid::new(0x1C1C22)} />"##,
        r##"<g w={count.get()} />"##,
        r##"<g w={[320.0, 180.0][wide as usize]} />"##,
        r##"<g on:click={state.on_close} />"##,
        r##"<g shadow={shadows} rounded={radius * 2.0} />"##,
        r##"<g w={Sizing::fill()} />"##,
        r##"<g h={Size::Fixed(12.0).px()} />"##,
        r##"<g fill={paint.clone()} />"##,
        r##"<img src={sources[index]} />"##,
    ] {
        assert_eq!(redundant_brace_sites(tree).len(), 1, "should be a site: {tree}");
    }
}

/// The field shorthand is two braces, and the inner pair is the payload: `glass={{
/// frost: 20.0 }}` is not a value that could be written bare, and neither is a
/// struct literal, a block, an `if` or a closure — each of those needs the
/// whitespace at its top level, which is exactly what the bare spelling ends at.
#[test]
fn a_shorthand_a_block_an_if_and_a_closure_keep_their_braces() {
    for tree in [
        r##"<g glass={{ frost: 20.0 }} />"##,
        r##"<g ratio={ let half = 0.375; half } />"##,
        r##"<g x={Point { a: 1.0 }} />"##,
        r##"<g w={ if wide { 320.0 } else { 180.0 }} />"##,
        r##"<g w={match size { 0 => 1.0, _ => 2.0 }} />"##,
        r##"<g on:click={move |_: &ClickInfo| press()} />"##,
        r##"<g w={ 1.0 .. 2.0 } />"##,
        r##"<g w={&handle} />"##,
        r##"<g w={*tone} />"##,
        r##"for row in rows.get() key={.id} { "x" }"##,
        r##"<col>{"123"}</col>"##,
        r##"<g>{ if a { 1 } else { 2 } }</g>"##,
    ] {
        assert!(redundant_brace_sites(tree).is_empty(), "should not be a site: {tree}");
    }
}

/// Two attributes on one line are two sites, so each finding names its own.
#[test]
fn each_braced_attribute_is_its_own_site() {
    assert_eq!(redundant_brace_sites(r##"<g gap={6} p={10} />"##).len(), 2);
}

/// The event name is not a Rust name: the platform vocabulary is hyphenated.
#[test]
fn an_underscored_attribute_name_is_a_site() {
    for tree in [
        r##"<g on:pointer_down={press} />"##,
        r##"<g on:key_down={press} on:drag_step={step} />"##,
        r##"<g max_lines=3 />"##,
        r##"<col text:font_family="Inter">"x"</col>"##,
        r##"<img bind_ref={handle} />"##,
        r##"<Comp required_prop=1 />"##,
    ] {
        assert!(
            !snake_attribute_sites(tree).is_empty(),
            "should be a site: {tree}"
        );
    }
    assert_eq!(snake_attribute_sites(r##"<g on:key_down={press} />"##).len(), 1);
    // The name, not the value: a value is code and its identifiers are Rust's.
    assert!(snake_attribute_sites(r##"<g w={let max_w = 4; max_w} />"##).is_empty());
    assert!(snake_attribute_sites(r##"<g label="a_b" />"##).is_empty());
}

/// The preferred spelling.
#[test]
fn a_kebab_attribute_name_is_not_a_site() {
    for tree in [
        r##"<g on:pointer-down={press} />"##,
        r##"<g on:drag-start={press} />"##,
        r##"<g max-lines=3 />"##,
        r##"<col text:font-family="Inter">"x"</col>"##,
        r##"<img bind-ref={handle} />"##,
        r##"<g @hovered={on} if @hovered { fill="red" } />"##,
    ] {
        assert!(snake_attribute_sites(tree).is_empty(), "not a site: {tree}");
    }
}

/// A path followed by another brace keeps its own: `fill=tone {..paint}` would
/// read as the struct literal `tone { ..paint }` and lose the next attribute.
#[test]
fn a_path_before_a_block_attribute_keeps_its_braces() {
    for tree in [
        r##"<g fill={tone} {..paint} />"##,
        r##"<g fill={Color::RED} {computed_key()} />"##,
    ] {
        assert!(
            redundant_brace_sites(tree).is_empty(),
            "should not be a site: {tree}"
        );
    }
}

/// A literal before a block attribute is not ambiguous — a brace cannot extend a
/// number or a string — so those braces still go.
#[test]
fn a_literal_before_a_block_attribute_loses_its_braces() {
    assert_eq!(
        redundant_brace_sites(r##"<g w={4} {computed_key()} />"##).len(),
        1
    );
}
