// Responsibility: Regression tests for the textual call analysis — statements, call sites, argument
// lists and signature width.

use super::{arguments, call_sites, statements, wide_signatures};

fn lines(source: &str) -> Vec<String> {
    source.lines().map(str::to_owned).collect()
}

/// A call that wraps is one statement, reported at its first line: this is the
/// shape every hook call in this tree takes.
#[test]
fn a_wrapped_call_is_one_statement_at_its_first_line() {
    let source = "let drag = use_drag(\n    Spring::snappy(),\n    DragAxis::X,\n);\n";
    let joined = statements(&lines(source));

    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].0, 1);
    assert!(joined[0].1.contains("DragAxis::X"));
}

#[test]
fn a_comment_line_is_not_a_statement() {
    let source = "// shadow=\"0 8 24\" in a doc comment\nlet x = 1;\n";

    let joined = statements(&lines(source));

    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].0, 2);
}

/// A macro's arguments are a different grammar: `vec![…]` is an *opaque
/// argument* a rule looks for, never a call to analyse.
#[test]
fn a_macro_invocation_is_not_a_call_site() {
    let sites = call_sites("let v = vec![1, 2]; let c = build(1, 2);");

    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].0, "build");
}

#[test]
fn a_path_callee_reports_its_last_segments() {
    let sites = call_sites("Spring::snappy()");

    assert_eq!(sites[0].0, "Spring::snappy");
    assert!(sites[0].1.trim().is_empty());
}

/// Depth-aware: a wrapped type or a closure's own arguments stay one entry.
#[test]
fn argument_lists_split_only_at_the_top_level() {
    let split = arguments("move |a, b| f(a) + b, [f32; 4], impl Into<String>, None");

    assert_eq!(split.len(), 4);
    assert_eq!(split[1], "[f32; 4]");
    assert_eq!(split[3], "None");
}

#[test]
fn a_wide_definition_is_found_across_lines() {
    let source = "pub fn wide(\n    a: f32,\n    b: f32,\n    c: f32,\n    d: f32,\n) {}\n";

    assert_eq!(wide_signatures(&lines(source), 3), vec![1]);
}

/// Component arguments are named attributes in RSX, not positional call arguments.
#[test]
fn component_props_are_not_counted_as_positional_api_arguments() {
    let source = "/// A component.\n#[component]\npub fn Card(title: &str, body: &str, tone: Tone, child: Element) {}\n";

    assert!(wide_signatures(&lines(source), 3).is_empty());
}

#[test]
fn builder_methods_are_not_counted_as_positional_api_arguments() {
    let source = "#[builder]\npub fn keyframes(self, position: Position, span: f32, write: Write, points: Points) -> Self {}\n";

    assert!(wide_signatures(&lines(source), 3).is_empty());
}

#[test]
fn free_builder_functions_are_not_counted_as_positional_api_arguments() {
    let source = "#[bon::builder]\npub fn present(engine: Engine, backend: Backend, resize: Resize, scale: f64) {}\n";

    assert!(wide_signatures(&lines(source), 3).is_empty());
}

#[test]
fn configured_builder_functions_are_not_counted_as_positional_api_arguments() {
    let source = "#[builder(const)]\npub fn layout(direction: Direction, gap: Gap, distribution: Distribution, wrap: Wrap) {}\n";

    assert!(wide_signatures(&lines(source), 3).is_empty());
}

#[test]
fn the_receiver_is_not_a_positional_parameter() {
    let source = "pub fn with(&mut self, a: impl Into<String>, b: [f32; 4]) -> Self {}\n";

    assert!(wide_signatures(&lines(source), 3).is_empty());
}

/// The `>` of a return arrow is not a closing bracket. Counting it as one ends
/// the walk early, and in `arguments` it drives the depth negative, which stops
/// the split — so `f: impl Fn() -> bool` glues itself to the parameter after
/// it and a four-parameter `pub fn` reports three.
#[test]
fn a_return_arrow_is_not_a_closing_bracket() {
    let source = "pub fn wide(a: f32, transform: impl Fn() -> bool, b: f32, c: f32) {}\n";

    assert_eq!(wide_signatures(&lines(source), 3), vec![1]);
}

#[test]
fn a_return_arrow_keeps_the_parameter_list_split() {
    let split = arguments("a: f32, transform: impl Fn() -> bool, b: f32");

    assert_eq!(
        split,
        vec!["a: f32", "transform: impl Fn() -> bool", "b: f32"]
    );
}

/// The same bracket, legitimately closing a generic: the pair still matches.
#[test]
fn a_generic_angle_bracket_still_nests() {
    let split = arguments("a: impl Into<Vec<f32>>, b: f32");

    assert_eq!(split, vec!["a: impl Into<Vec<f32>>", "b: f32"]);
}

/// A declaration opens a parenthesis like a call does. Reporting the definition
/// of `use_layout` as a site of "stop calling `use_layout`" would make the rule
/// report the hook it is asking authors to stop calling.
#[test]
fn a_declaration_is_not_a_call_site() {
    let sites =
        call_sites("pub fn use_layout(target: ElementRef, spring: Spring) -> Signal<f32> {");

    assert!(sites.is_empty(), "{sites:?}");
}

/// A method lives inside an `impl` block: the brace on line 1 must not swallow
/// the declaration, or every wide method in the tree goes unreported.
#[test]
fn a_wide_method_inside_an_impl_block_is_found() {
    let source = "impl Widget {\n    pub fn wide(a: f32, b: f32, c: f32, d: f32) -> Self {\n        self\n    }\n}\n";

    assert_eq!(wide_signatures(&lines(source), 3), vec![2]);
}
