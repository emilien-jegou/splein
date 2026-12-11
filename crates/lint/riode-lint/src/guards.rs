// Responsibility: The two shapes the gate refuses — an assertion that cannot fail, and a read that
// grows without a bound.

use std::path::Path;

use crate::allow::Allowed;
use crate::baseline::Violations;
use crate::calls;
use crate::files;
use crate::Config;

/// An assertion whose condition is a tautology: it reads as evidence and proves
/// nothing.
pub(crate) const VACUOUS_ASSERTION: &str = "vacuous-assertion";

/// A reader whose record has no ceiling: the producer decides how much memory
/// the read costs.
pub(crate) const UNBOUNDED_READ: &str = "unbounded-read";

/// Collects one violation per site of each guard rule.
///
/// A guard is a shape, not a type check: `--report` names the site and the fix
/// is written next to it. Test sources are scanned only for the rules the policy
/// lists in `scan_tests`, because a test may read lines freely and may assert
/// what a test needs — but nobody needs an assertion that cannot fail.
pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    for path in files::rust_files(root, config) {
        let relative = files::relative(root, &path);
        let lines = files::lines(&path);
        let allowed = Allowed::read(&lines);
        let file_is_test = files::is_test_path(&relative);
        let test_regions = files::cfg_test_regions(&lines);
        // Line by line, on purpose: both rules are a spelling *on a line*, and a
        // finding has to land on the line a human edits — the same line the
        // inline escape is written on. A guard whose shape wraps is a false
        // negative here, which costs a review comment rather than a muted rule.
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            if line.trim_start().starts_with("//") {
                continue;
            }
            let flat = calls::collapse(line);
            let testing = file_is_test
                || test_regions
                    .iter()
                    .any(|(start, end)| number >= *start && number <= *end);
            for (rule, found) in [
                (VACUOUS_ASSERTION, asserts_nothing(&flat)),
                (UNBOUNDED_READ, grows_without_bound(&flat)),
            ] {
                if !found || allowed.permits(number, rule) {
                    continue;
                }
                if testing && !config.scans_tests(rule) {
                    continue;
                }
                violations.insert((rule.to_string(), format!("{relative}:{number}")));
            }
        }
    }
    violations
}

/// The assertion families whose condition can be a tautology.
///
/// Spelled without the bang, and the bang is added at the match, so that this
/// rule's own source is not a site of itself — the same reason `panics.rs` stores
/// its macros without theirs.
const ASSERTIONS: [&str; 2] = ["assert", "debug_assert"];

/// The read calls that grow whatever the peer decides to send. Assembled, for the
/// same reason as [`ASSERTIONS`]: a needle written whole is a site of itself.
const UNBOUNDED: [&str; 2] = [concat!(".read_line", "("), concat!(".read_to_string", "(")];

/// The one read that is only unbounded when its receiver buffers a stream:
/// `str::lines()` splits text already in memory and grows nothing.
const LINES: &str = ".lines()";

/// Whether `line` is an assertion that cannot fail.
///
/// Two spellings: a disjunction with a literal `true`, and a literal `true` as the
/// whole condition. Whitespace is already collapsed by the caller, so a needle
/// carries single spaces.
fn asserts_nothing(line: &str) -> bool {
    let asserted = ASSERTIONS
        .iter()
        .any(|family| line.contains(&format!("{family}!(")));
    if !asserted {
        return false;
    }
    line.contains("|| true")
        || ASSERTIONS
            .iter()
            .any(|family| line.contains(&format!("{family}!(true")))
}

/// Whether `line` reads a record it cannot size.
///
/// `BufReader`/`BufRead` is what makes `lines()` a stream read; `read_line` and
/// `read_to_string` as *methods* are unambiguous, and `fs::read_to_string` — the
/// path-taking function, which has no receiver — is a different call, so it stays
/// out of scope by construction.
fn grows_without_bound(line: &str) -> bool {
    let buffered = line.contains(LINES) && line.contains("BufRe");
    buffered || UNBOUNDED.iter().any(|call| line.contains(call))
}

#[cfg(test)]
#[path = "guards_tests.rs"]
mod tests;
