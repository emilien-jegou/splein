// Responsibility: Template hole scanning for view-level interpolation — pure string scanning, no syntax.

/// One interpolation hole in a template string: the identifier (or positional
/// digits) naming its source, and the format spec between `:` and `}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hole {
    /// The hole's name: an identifier, or digits for a positional hole.
    pub(crate) name: String,
    /// The format spec between `:` and `}`, without the leading colon.
    pub(crate) spec: String,
}

impl Hole {
    /// Whether this hole is positional — empty or all digits.
    pub(crate) fn is_positional(&self) -> bool {
        self.name.is_empty() || self.name.chars().all(|c| c.is_ascii_digit())
    }
}

/// Scans a template string for interpolation holes.
///
/// Returns `None` when the string has none — the caller keeps the literal
/// as-is. `{{` and `}}` are escaped literal braces, exactly as in `format!`.
pub(crate) fn holes(template: &str) -> Option<Vec<Hole>> {
    let mut holes = Vec::new();
    let mut chars = template.chars().peekable();
    let mut found = false;
    while let Some(c) = chars.next() {
        if c == '{' { match chars.peek() {
            Some('{') => {
                chars.next();
            }
            _ => {
                found = true;
                holes.push(read_hole(&mut chars));
            }
        } }
    }
    found.then_some(holes)
}

/// Splits a template into its literal pieces and holes in one pass.
///
/// The pieces are the literal fragments between holes, with `{{`/`}}`
/// escapes preserved for `format!` to re-read; `join_pieces` reassembles
/// them. Returns no pieces beyond the whole string when there are no holes.
pub(crate) fn pieces(template: &str) -> (Vec<String>, Vec<Hole>) {
    let mut pieces: Vec<String> = Vec::new();
    let mut holes_out = Vec::new();
    let mut current = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                current.push_str("{{");
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                current.push_str("}}");
            }
            '{' => {
                pieces.push(std::mem::take(&mut current));
                holes_out.push(read_hole(&mut chars));
            }
            other => current.push(other),
        }
    }
    pieces.push(current);
    (pieces, holes_out)
}

/// Whether the template contains a hole.
#[cfg(test)]
pub(crate) fn has_holes(template: &str) -> bool {
    holes(template).is_some()
}

/// Reads one hole's contents, `chars` positioned just past the opening `{`.
/// Leaves `chars` past the closing `}`.
fn read_hole(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Hole {
    let mut name = String::new();
    let mut spec = String::new();
    let mut in_spec = false;
    for c in chars.by_ref() {
        match c {
            '}' => break,
            ':' if !in_spec => in_spec = true,
            _ => {
                if in_spec {
                    spec.push(c);
                } else {
                    name.push(c);
                }
            }
        }
    }
    Hole { name, spec }
}

/// Reassembles the template: literal pieces joined by one placeholder per
/// hole, the placeholder carrying the hole's spec — the string a generated
/// `format!` consumes.
pub(crate) fn join_pieces(pieces: &[String], holes: &[Hole]) -> String {
    let mut out = String::new();
    for (index, piece) in pieces.iter().enumerate() {
        out.push_str(piece);
        if let Some(hole) = holes.get(index) {
            let spec = if hole.spec.is_empty() { String::new() } else { format!(":{}", hole.spec) };
            std::fmt::Write::write_fmt(&mut out, format_args!("{{{spec}}}")).expect("writes to a `String` never fail");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_braces_are_not_holes() {
        assert!(!has_holes("{{literal}} 12"));
        assert!(holes("{{a}} {b}").unwrap().len() == 1);
    }

    #[test]
    fn holes_carry_name_and_spec() {
        let holes = holes("0 {y} 12 {a:.2}").unwrap();
        assert_eq!(holes.len(), 2);
        assert_eq!(holes[0].name, "y");
        assert!(holes[0].spec.is_empty());
        assert_eq!(holes[1].name, "a");
        assert_eq!(holes[1].spec, ".2");
    }

    #[test]
    fn positional_holes_are_recognized() {
        let holes = holes("{} and {}").unwrap();
        assert!(holes.iter().all(|h| h.is_positional()));
    }
}
