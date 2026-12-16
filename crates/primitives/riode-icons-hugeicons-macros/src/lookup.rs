// Responsibility: Nearest-name search for a mistyped icon — the suggestion list an error prints.

//! A typo is one character away from an icon, or it is the head of one, or it is nothing like the set
//! at all. The cases want different answers, and the difference is a floor: below it, silence is
//! better than a guess, because a wrong name is a wrong word taught to the author — the rule
//! `roadmap/lint.md` holds a diagnostic to.
//!
//! # The score
//!
//! Three readings of "close", maxed:
//!
//! - **Spelling**: `1 - distance / longer`, with Damerau–Levenshtein distance, so `minus-sgin`
//!   reaches `minus-sign` by one transposition instead of by two rewrites.
//! - **Head**: the same reading against the *leading run* of the name, as many characters as the
//!   query has. A name is `word-word`, and a hand that gets the head nearly right and stops
//!   (`mniuss`, `mnius`, `humburger`) has said which name it means; judging it against the whole
//!   stem would count the tail it never typed as a mistake. From [`HEAD_LENGTH`] characters up,
//!   because one or two letters reach anything.
//! - **Prefix**: a name that starts with the query, or a query that starts with the name, is at least
//!   [`PREFIX_SCORE`] — a reader typing half a name means that name, before they mean anything
//!   spelled like it. The reverse direction is allowed only a short tail ([`TAIL`]), or `zzzzqqqq`
//!   would summon `zzz`.
//!
//! Only candidates at or above [`THRESHOLD`] survive, best first, at most [`LIMIT`] of them.

/// How many names an error offers.
pub(crate) const LIMIT: usize = 4;

/// The floor a candidate must clear to be worth printing.
///
/// Set by the cases the crate's docs promise: `mniuss` → `minus-sign` scores 0.67 and is printed,
/// `trash` → `bash` scores 0.60 and is not — half the set is one substitution away from a
/// five-letter word, and printing four of those is noise, not help.
pub(crate) const THRESHOLD: f32 = 0.62;

/// What a name that merely *starts* the same way is worth. Above the floor on purpose: a reader
/// typing half a name means the icon, and the list should say so before it says anything else.
const PREFIX_SCORE: f32 = 0.7;

/// How many characters a query needs before its leading run is read as a name's head.
const HEAD_LENGTH: usize = 4;

/// How much longer than an icon name a query may be and still count as starting with it.
const TAIL: usize = 3;

/// The nearest names to `query`, best first, capped at `limit`.
pub(crate) fn suggest(query: &str, names: &[String], limit: usize) -> Vec<String> {
    let query = query.trim().trim_end_matches(".svg").to_ascii_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(f32, &String)> = names
        .iter()
        .filter_map(|name| {
            let score = score(&query, name);
            (score >= THRESHOLD).then_some((score, name))
        })
        .collect();
    // Best first; then the shorter name, because `minus-sign` is a nearer answer to `min` than
    // `minus-plus-circle-02`; then the name, so a rebuild on another filesystem prints one list.
    scored.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| left.1.len().cmp(&right.1.len()))
            .then_with(|| left.1.cmp(right.1))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, name)| name.clone())
        .collect()
}

/// How much `name` looks like `query`, in `0..=1`.
fn score(query: &str, name: &str) -> f32 {
    let mut best = similarity(query, name);
    let head = query.chars().count().max(HEAD_LENGTH);
    if let Some(lead) = leading_run(name, head) {
        best = best.max(similarity(query, lead));
    }
    let starts = name.starts_with(query)
        || (query.starts_with(name) && query.len() - name.len() <= TAIL);
    if starts {
        best = best.max(PREFIX_SCORE);
    }
    best
}

/// The first `count` characters of `name`, when the name runs past them.
///
/// `None` for a name that is no longer than the query: it has no head the query is a typo of, and
/// comparing the two in full is what the spelling reading already did.
fn leading_run(name: &str, count: usize) -> Option<&str> {
    let mut end = 0;
    for (chars, (index, letter)) in name.char_indices().enumerate() {
        if chars == count {
            return Some(&name[..end]);
        }
        end = index + letter.len_utf8();
    }
    None
}

/// `1 - distance / longer`, the reading of a Damerau–Levenshtein distance as a fraction.
fn similarity(left: &str, right: &str) -> f32 {
    let longest = left.chars().count().max(right.chars().count());
    if longest == 0 {
        return 1.0;
    }
    let distance = distance(left, right);
    1.0 - distance as f32 / longest as f32
}

/// Damerau–Levenshtein distance: insertions, deletions, substitutions, and one transposition of
/// adjacent characters, which is what a hand types when it gets `sign` wrong as `sgin`.
pub(crate) fn distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    // The whole table, because a transposition looks two rows back.
    let mut rows: Vec<Vec<usize>> = vec![vec![0; right.len() + 1]; left.len() + 1];
    for (column, cell) in rows[0].iter_mut().enumerate() {
        *cell = column;
    }
    for row in 1..=left.len() {
        rows[row][0] = row;
        for column in 1..=right.len() {
            let substitution = usize::from(left[row - 1] != right[column - 1]);
            let mut best = (rows[row - 1][column] + 1)
                .min(rows[row][column - 1] + 1)
                .min(rows[row - 1][column - 1] + substitution);
            if row > 1
                && column > 1
                && left[row - 1] == right[column - 2]
                && left[row - 2] == right[column - 1]
            {
                best = best.min(rows[row - 2][column - 2] + 1);
            }
            rows[row][column] = best;
        }
    }
    rows[left.len()][right.len()]
}
