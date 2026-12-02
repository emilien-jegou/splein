// Responsibility: Template hole scanning for `use_format!` — pure string scanning, no syntax.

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

/// Splits a template into its literal pieces and holes in one pass.
/// The pieces are the literal fragments between holes, with `{{`/`}}`
/// escapes preserved for `format!` to re-read.
pub(crate) fn pieces(template: &str) -> (Vec<String>, Vec<Hole>) {
    let mut pieces: Vec<String> = Vec::new();
    let mut holes_out: Vec<Hole> = Vec::new();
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
