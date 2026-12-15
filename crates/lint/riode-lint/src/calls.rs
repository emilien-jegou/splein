// Responsibility: Textual Rust call and signature shapes — bracket matching, call sites, argument
// lists — shared by the practice rules.

/// The nesting depth of a slice of Rust source, matched **by bracket kind**.
///
/// A flat `open +1 / close -1` count is wrong on one shape that this tree is
/// full of: `>` is a closer, and a return arrow is spelled `->`. Counting the
/// arrow's `>` ends an argument list early, and — worse, because it is silent —
/// drives the depth negative, which makes an enclosing `,` stop splitting.
/// `pub fn f(a: f32, t: impl Fn() -> bool, b: f32, c: f32)` then reads as three
/// parameters and a rule looking for four reports nothing.
///
/// So a closer only pops a matching opener. An unmatched `>` (an arrow, a
/// comparison) and an unmatched `<` are ignored rather than trusted, which
/// makes the walk a *lower bound* on the true nesting: it can under-split a
/// pathological line, never over-split a real one.
#[derive(Default)]
struct Nest {
    open: Vec<char>,
}

impl Nest {
    /// The number of brackets still open.
    fn depth(&self) -> usize {
        self.open.len()
    }

    /// Consumes `ch` if it closes the bracket that is currently open.
    fn step(&mut self, ch: char) {
        match ch {
            '(' => self.open.push(')'),
            '[' => self.open.push(']'),
            '{' => self.open.push('}'),
            '<' => self.open.push('>'),
            ')' | ']' | '}' | '>' if self.open.last() == Some(&ch) => {
                self.open.pop();
            }
            _ => {}
        }
    }
}

/// Joins physical lines into logical lines, so a matcher can read a call as one
/// shape.
///
/// The join is **parenthesis-only**, and that is deliberate: it is a call that
/// wraps, and a `(` that is still open at the end of a line is the one honest
/// "this continues". Counting braces would glue a whole `impl` block or a
/// function body into a single statement, which loses every `pub fn` inside it
/// and attributes every call to the block's first line.
///
/// Each entry is the logical line's first line number (1-based) and its text,
/// whitespace collapsed — reporting the start is what a human wants to jump to.
/// Comment lines are dropped: a `// shadow="0pt 8pt 24pt"` in a doc comment is
/// documentation, not a site. A line that never closes is dropped rather than
/// glued onto the rest of the file.
pub(crate) fn statements(lines: &[String]) -> Vec<(usize, String)> {
    const WIDEST_WRAP: usize = 16;
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if lines[index].trim_start().starts_with("//") {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut text = String::new();
        let mut taken = 0;
        let mut complete = false;
        while index < lines.len() && taken < WIDEST_WRAP {
            if !lines[index].trim_start().starts_with("//") {
                text.push_str(lines[index].trim());
                text.push(' ');
            }
            taken += 1;
            index += 1;
            if parens_balanced(&text) {
                complete = true;
                break;
            }
        }
        if complete {
            out.push((start, text));
        }
    }
    out
}

/// Collapses every run of whitespace to one space and trims the ends, so a
/// matcher reads a statement's shape instead of its indentation.
///
/// A logical line keeps its newlines out — [`statements`] already joined them —
/// but keeps the spacing inside them, because a needle like `let _ =` is two
/// tokens and collapsing all whitespace would merge them.
pub(crate) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether every parenthesis in `text` is closed.
fn parens_balanced(text: &str) -> bool {
    let mut depth = 0i32;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return true;
        }
    }
    depth == 0
}

/// Every call in `text`, as `(callee, arguments)` pairs.
///
/// The callee is the identifier chain immediately before the parenthesis, so
/// `a::b::c(x)` reports `a::b::c`. A macro invocation reports nothing: the
/// character before its parenthesis is `!`, and a macro's arguments are a
/// different grammar (`vec![…]` is also one of the *opaque* arguments a rule
/// looks for, not a call to analyse).
pub(crate) fn call_sites(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices('(') {
        let mut start = at;
        while start > 0 {
            let previous = text[..start].chars().next_back().unwrap_or(' ');
            if previous.is_alphanumeric() || previous == '_' || previous == ':' {
                start -= previous.len_utf8();
            } else {
                break;
            }
        }
        let callee = &text[start..at];
        if callee.is_empty() || !callee.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            continue;
        }
        if follows_fn_keyword(&text[..start]) {
            continue;
        }
        if let Some(arguments) = group_after(text, at) {
            out.push((callee.to_string(), arguments.to_string()));
        }
    }
    out
}

/// Whether the identifier that starts here is being *declared* rather than
/// called.
///
/// `pub fn use_layout(target: ElementRef, spring: Spring)` opens a parenthesis
/// like a call does, and a rule looking for call sites would report the
/// definition of the very hook it asks authors to stop calling. A declaration
/// is not a site.
fn follows_fn_keyword(before: &str) -> bool {
    let trimmed = before.trim_end();
    let Some(head) = trimmed.strip_suffix("fn") else {
        return false;
    };
    head.is_empty() || !head.ends_with(|c: char| c.is_alphanumeric() || c == '_')
}

/// The text between the bracket at `open` and its match.
fn group_after(text: &str, open: usize) -> Option<&str> {
    let mut nest = Nest::default();
    for (offset, ch) in text[open..].char_indices() {
        nest.step(ch);
        if nest.depth() == 0 {
            return Some(&text[open + 1..open + offset]);
        }
    }
    None
}

/// Splits an argument list (or a parameter list) at top-level commas.
///
/// Depth-aware, so `[f32; 4]`, `impl Into<String>` and `map(|x| f(x, y))` each
/// stay one entry.
pub(crate) fn arguments(list: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut nest = Nest::default();
    let mut current = String::new();
    let mut in_parameters = false;
    for ch in list.chars() {
        if ch == '|' && nest.depth() == 0 && (in_parameters || opens_parameters(&current)) {
            // A closure's own parameter list is one entry: `move |a, b| f(a)`
            // passes one argument, and the comma inside `|…|` separates its
            // parameters, not the call's.
            in_parameters = !in_parameters;
            current.push(ch);
        } else if in_parameters {
            current.push(ch);
        } else {
            nest.step(ch);
            if ch == ',' && nest.depth() == 0 {
                out.push(current.trim().to_string());
                current.clear();
            } else {
                current.push(ch);
            }
        }
    }
    let last = current.trim();
    if !last.is_empty() {
        out.push(last.to_string());
    }
    out
}

/// Whether a `|` met at this point opens a closure's parameter list rather than
/// being a bitwise-or between two values.
///
/// The character before it decides: nothing, a separator or an opening bracket
/// opens one, and so does a closure keyword (`move |a, b|`). A value before it —
/// `flags | mask` — does not.
fn opens_parameters(current: &str) -> bool {
    let trimmed = current.trim_end();
    match trimmed.chars().next_back() {
        None => true,
        Some(',' | '(' | '{' | '[' | '=' | '>' | '|') => true,
        Some(found) if found.is_alphanumeric() || found == '_' => {
            let word = trimmed
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or("");
            matches!(word, "move" | "static" | "async" | "return" | "in")
        }
        Some(_) => false,
    }
}

/// Line numbers of `pub fn` definitions that exceed the positional budget.
///
/// The receiver is not an argument: `.chain()` on `self` is the shape the rule
/// steers towards. The declaration is matched at the *line*, not at the joined
/// statement, because a method lives inside an `impl` block whose own line says
/// nothing about it.
pub(crate) fn wide_signatures(lines: &[String], budget: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim_start().to_string();
        let is_public_fn = trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub async fn ")
            || trimmed.starts_with("pub const fn ")
            || trimmed.starts_with("pub unsafe fn ");
        if !is_public_fn || is_component(lines, index) || is_builder(lines, index) {
            index += 1;
            continue;
        }
        let start = index + 1;
        let mut declaration = String::new();
        while index < lines.len() && declaration.len() < 4000 {
            declaration.push_str(lines[index].trim());
            declaration.push(' ');
            index += 1;
            if parens_balanced(&declaration) {
                break;
            }
        }
        let Some(open) = declaration.find('(') else {
            continue;
        };
        let Some(params) = group_after(&declaration, open) else {
            continue;
        };
        let positional = arguments(params)
            .iter()
            .filter(|param| is_positional(param))
            .count();
        if positional > budget {
            out.push(start);
        }
    }
    out
}

/// Component parameters are named props at the RSX call site, not positional
/// Rust arguments, so signature width is not a useful warning for them.
fn is_component(lines: &[String], declaration: usize) -> bool {
    lines[..declaration]
        .iter()
        .rev()
        .map(|line| line.trim())
        .take_while(|line| line.is_empty() || line.starts_with("///") || line.starts_with("#["))
        .any(|line| line == "#[component]")
}

/// Builder methods expose named setters instead of their positional signature.
fn is_builder(lines: &[String], declaration: usize) -> bool {
    lines[..declaration]
        .iter()
        .rev()
        .map(|line| line.trim())
        .take_while(|line| line.is_empty() || line.starts_with("///") || line.starts_with("#["))
        .any(|line| {
            line == "#[builder]"
                || line.starts_with("#[builder(")
                || line == "#[bon::builder]"
                || line.starts_with("#[bon::builder(")
        })
}

/// Whether one parameter list entry is a named argument (`self` is not: it is
/// the receiver, and a chain reads it as the subject).
fn is_positional(param: &str) -> bool {
    let param = param.trim();
    !param.is_empty() && !param.ends_with("self")
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
