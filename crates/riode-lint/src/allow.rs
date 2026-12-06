// Responsibility: The inline suppression — `riode-lint: allow(<rules>): <reason>`, honoured on the
// line it is written on and nowhere else.

use std::collections::{BTreeMap, BTreeSet};

/// The allowances one file states, keyed by the line each is written on.
///
/// An allowance is local by construction: it never names a package, a directory
/// or a file, so a rule that uses this mechanism cannot drift into being about a
/// path. The reason is required — an escape with no reason is the silence the
/// rules exist to prevent — and a site that follows the rules again deletes one
/// comment rather than editing a policy file.
pub(crate) struct Allowed {
    by_line: BTreeMap<usize, BTreeSet<String>>,
}

/// The marker a comment carries to suppress a finding.
const MARKER: &str = "riode-lint:";

impl Allowed {
    /// Reads every allowance in `lines`.
    ///
    /// The marker may sit anywhere in a line, so the natural form — a trailing
    /// comment on the offending line — and the block form both work. A line
    /// without the closing `): reason` is not an allowance.
    pub(crate) fn read(lines: &[String]) -> Self {
        let mut by_line = BTreeMap::new();
        for (index, line) in lines.iter().enumerate() {
            let Some((rules, reason)) = parse(line) else {
                continue;
            };
            if reason.trim().is_empty() {
                continue;
            }
            let entry = by_line.entry(index + 1).or_insert_with(BTreeSet::new);
            for rule in rules.split(',') {
                let rule = rule.trim();
                if !rule.is_empty() {
                    entry.insert(rule.to_string());
                }
            }
        }
        Self { by_line }
    }

    /// Whether `line` allows `check`.
    ///
    /// A rule may be named bare or with the key it is stored under: both
    /// `silenced-error` and `practice:silenced-error` name the same rule, because
    /// the author reads the rule and the baseline reads the key.
    pub(crate) fn permits(&self, line: usize, check: &str) -> bool {
        let Some(rules) = self.by_line.get(&line) else {
            return false;
        };
        let wanted = bare(check);
        rules
            .iter()
            .any(|rule| rule == check || bare(rule) == wanted)
    }
}

/// A rule's name without the family key it is stored under.
fn bare(check: &str) -> &str {
    check.rsplit(':').next().unwrap_or(check)
}

/// The rules and reason a line states, if it states any.
fn parse(line: &str) -> Option<(&str, &str)> {
    let at = line.find(MARKER)?;
    let rest = line[at + MARKER.len()..].trim_start();
    let rest = rest.strip_prefix("allow(")?;
    let (rules, reason) = rest.split_once("):")?;
    Some((rules, reason))
}

#[cfg(test)]
#[path = "allow_tests.rs"]
mod tests;
