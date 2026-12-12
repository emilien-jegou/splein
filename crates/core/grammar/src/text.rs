// Responsibility: The text kit every grammar is written in — tokens with their byte offsets,
// numbers, durations, key=value pairs, comma lists and keyword normalization.

use super::finite::Finite;

/// Every token of `input`, each with the byte offset it starts at.
///
/// `separators` are the grammar's own punctuation (`:` between spring
/// parameters, `=` never — that one splits a token's two halves). Whitespace is
/// always a separator, empty tokens never appear, and the offsets are what let
/// a grammar say *which* token was wrong instead of *that* one was.
pub fn tokens<'a>(input: &'a str, separators: &[char]) -> Vec<(usize, &'a str)> {
    let mut tokens = Vec::new();
    let mut start = None;
    for (at, found) in input.char_indices() {
        let boundary = found.is_whitespace() || separators.contains(&found);
        match (boundary, start) {
            (true, Some(from)) => {
                tokens.push((from, &input[from..at]));
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    if let Some(from) = start {
        tokens.push((from, &input[from..]));
    }
    tokens
}

/// A finite number, or `None` — `inf` and `NaN` parse as numbers but are not
/// grammar values, and [`Finite`] is the type that says so.
pub fn number(token: &str) -> Option<Finite> {
    Finite::new(token.trim().parse::<f32>().ok()?)
}

/// A duration in seconds: `300ms`, `0.3s`, or a bare number of seconds.
///
/// Three spellings rather than one because every source of durations in the
/// ecosystem uses a different one, and refusing two of them is how a grammar
/// gains a second implementation.
pub fn seconds(token: &str) -> Option<Finite> {
    let token = token.trim();
    if let Some(ms) = token.strip_suffix("ms") {
        Finite::new(ms.trim().parse::<f32>().ok()? / 1000.0)
    } else if let Some(whole) = token.strip_suffix('s') {
        number(whole)
    } else {
        number(token)
    }
}

/// A `key=value` token's two halves, trimmed of the `=`.
pub fn key_value(token: &str) -> Option<(&str, &str)> {
    token.split_once('=')
}

/// The inside of `name(...)` when `token` is exactly that call, trimmed.
///
/// One reader for the whole kit: `fill(2)`, `clamp(120, fill, 300)` and `repeat(3, fill)` are the
/// same shape, and a grammar that spelled its own would accept `fill (2)` or `fill(2))` on its own
/// terms.
pub fn call<'a>(token: &'a str, name: &str) -> Option<&'a str> {
    let open = token.find('(')?;
    if !token[..open].trim().eq_ignore_ascii_case(name) {
        return None;
    }
    token[open + 1..].strip_suffix(')').map(str::trim)
}

/// An allocation weight: a whole number from 1.
///
/// `fill(0)` and `fill(2.5)` are refused rather than rounded: half a share is not a thing the
/// allocator can honour, and a zero share is a track that occupies nothing while still taking a gap.
pub fn weight(argument: &str, at: usize) -> crate::Result<u16> {
    match argument.trim().parse::<u16>() {
        Ok(0) | Err(_) => Err(crate::Error::new(
            at,
            format!("`{}` is not an allocation weight: a weight is a whole number from 1", argument.trim()),
        )),
        Ok(weight) => Ok(weight),
    }
}

/// A comma-separated list's items, in order, trimmed and not deduplicated.
///
/// Empty items are kept: an author who wrote `snap=0,,220` gets a message about
/// the empty item rather than a silently shorter list.
pub fn list(token: &str) -> Vec<&str> {
    token.split(',').map(str::trim).collect()
}

/// A keyword as the grammars compare it: lowercase, `_` read as `-`.
///
/// `out_cubic`, `Out-Cubic` and `OUT-CUBIC` are one word. This is the only
/// leniency in the kit — a vocabulary that needs more aliases spells them
/// explicitly in its own table.
pub fn normalize(word: &str) -> String {
    crate::spelling::kebab(&word.trim().to_lowercase())
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn tokens_carry_the_offset_they_started_at() {
        let found = tokens("spring:bounce=0.4 :duration=0.6", &[':']);
        assert_eq!(
            found,
            vec![
                (0, "spring"),
                (7, "bounce=0.4"),
                (19, "duration=0.6"),
            ]
        );
    }

    #[test]
    fn empty_tokens_never_appear() {
        assert_eq!(tokens("  a::b  ", &[':']), vec![(2, "a"), (5, "b")]);
        assert!(tokens("", &[':']).is_empty());
        assert!(tokens(" \t ", &[':']).is_empty());
    }

    #[test]
    fn a_duration_reads_in_three_spellings() {
        assert_eq!(seconds("300ms").map(Finite::get), Some(0.3));
        assert_eq!(seconds("0.3s").map(Finite::get), Some(0.3));
        assert_eq!(seconds("0.3").map(Finite::get), Some(0.3));
        assert_eq!(seconds("300ms ").map(Finite::get), Some(0.3));
        assert_eq!(seconds("fast"), None);
    }

    #[test]
    fn a_non_finite_number_is_not_a_number() {
        assert_eq!(number("inf"), None);
        assert_eq!(number("NaN"), None);
        assert_eq!(number("1.5").map(Finite::get), Some(1.5));
    }

    /// Every spelling of a duration goes through the same filter, including the
    /// two that used to parse their own `f32` — `300ms` and `0.3s` are the
    /// spellings an author uses most, and the ones that used to let `inf`
    /// through to a node's enter timer.
    #[test]
    fn seconds_refuses_non_finite() {
        for word in ["infms", "NaNs", "inf", "nan", "1e40s", "1e40ms"] {
            assert_eq!(seconds(word), None, "`{word}` is not a duration");
        }
        let huge = seconds("1e38ms").expect("a large but finite delay").get();
        assert!((huge - 1e35).abs() / 1e35 < 1e-6, "300ms-style arithmetic");
    }

    #[test]
    fn a_list_keeps_its_empty_items() {
        assert_eq!(list("0, 110 ,220"), vec!["0", "110", "220"]);
        assert_eq!(list("0,,220"), vec!["0", "", "220"]);
    }

    #[test]
    fn keywords_ignore_case_and_underscores() {
        assert_eq!(normalize("Out_Cubic").as_str(), "out-cubic");
        assert_eq!(normalize(" SPRING ").as_str(), "spring");
        assert_eq!(key_value("snap=0,1"), Some(("snap", "0,1")));
        assert_eq!(key_value("momentum"), None);
    }
}
