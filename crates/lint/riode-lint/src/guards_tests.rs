// Responsibility: Regression tests for the guard rules — what an assertion that cannot fail is, what
// a read without a bound is, and which sources each rule looks at.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{inspect, UNBOUNDED_READ, VACUOUS_ASSERTION};
use crate::Config;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A throwaway workspace root holding `(relative path, contents)` files.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "riode-lint-guards-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        for (relative, contents) in files {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        Self { root }
    }

    fn findings(&self, config: &Config) -> Vec<(String, String)> {
        inspect(&self.root, config).into_iter().collect()
    }

    /// The workspace preset's settings for these two rules: tests are in scope
    /// for the assertion rule and nothing else.
    fn config() -> Config {
        Config {
            roots: vec!["crates".to_string()],
            scan_tests: vec![VACUOUS_ASSERTION.to_string()],
            ..Config::default()
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

/// The condition is assembled from a piece, so this file does not read as a site
/// of the rule it is testing — the rule fires on the line, and a fixture holds the
/// pattern as text.
const ALWAYS_TRUE: &str = " || true";

fn tautology() -> String {
    format!(
        "fn check(active: bool) {{\n    assert!(active{}); // a fresh session was started\n}}\n",
        ALWAYS_TRUE
    )
}

#[test]
fn a_disjunction_with_true_is_a_vacuous_assertion() {
    let source = tautology();
    let fixture = Fixture::new(&[("crates/app/src/lib.rs", source.as_str())]);

    assert_eq!(
        fixture.findings(&Fixture::config()),
        vec![
            (VACUOUS_ASSERTION.to_string(), "crates/app/src/lib.rs:2".to_string())
        ]
    );
}

/// The rule is about the condition, not about `assert!`: a condition that can be
/// false is the whole point of an assertion.
#[test]
fn an_assertion_that_can_fail_is_not_reported() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn check(active: bool) {\n    assert!(active);\n    debug_assert!(active, \"held\");\n}\n",
    )]);

    assert!(fixture.findings(&Fixture::config()).is_empty());
}

#[test]
fn a_literal_true_condition_is_reported() {
    let source = format!("fn check() {{\n    assert!({}, \"nothing\");\n}}\n", "true");
    let fixture = Fixture::new(&[("crates/app/src/lib.rs", source.as_str())]);

    assert_eq!(fixture.findings(&Fixture::config()).len(), 1);
}

/// The reason this rule needs `scan_tests`: a regression test is exactly where a
/// tautology does the most damage, because it is read as the evidence.
#[test]
fn test_sources_are_scanned_when_the_rule_opts_in() {
    let source = tautology();
    let fixture = Fixture::new(&[("crates/app/src/flow_tests.rs", source.as_str())]);

    let mut off = Fixture::config();
    off.scan_tests.clear();
    assert!(fixture.findings(&off).is_empty());

    assert_eq!(fixture.findings(&Fixture::config()).len(), 1);
}

/// A test source holds tests, but it may also hold the rule's other subject — and
/// that one is not about tests, so it is not scanned there.
#[test]
fn a_rule_that_did_not_opt_in_stays_out_of_test_sources() {
    let fixture = Fixture::new(&[(
        "crates/app/src/reader_tests.rs",
        "fn drain(reader: &mut impl BufRead) {\n    for line in BufReader::new(reader).lines() {}\n}\n",
    )]);

    assert!(fixture.findings(&Fixture::config()).is_empty());
}

#[test]
fn a_buffered_lines_read_is_an_unbounded_read() {
    let fixture = Fixture::new(&[(
        "crates/app/src/server.rs",
        "fn serve(stream: UnixStream) {\n    for line in BufReader::new(stream).lines() {\n        handle(line);\n    }\n}\n",
    )]);

    assert_eq!(
        fixture.findings(&Fixture::config()),
        vec![(UNBOUNDED_READ.to_string(), "crates/app/src/server.rs:2".to_string())]
    );
}

#[test]
fn read_line_and_a_reader_read_to_string_are_unbounded() {
    let fixture = Fixture::new(&[(
        "crates/app/src/wire.rs",
        "fn read(stream: &mut impl BufRead) -> String {\n    let mut line = String::new();\n    stream.read_line(&mut line).ok();\n    let mut text = String::new();\n    stream.read_to_string(&mut text).ok();\n    text\n}\n",
    )]);

    assert_eq!(fixture.findings(&Fixture::config()).len(), 2);
}

/// `str::lines()` splits text already in memory and `fs::read_to_string` takes a
/// path: neither is a record a peer gets to size.
#[test]
fn splitting_a_string_or_reading_a_path_is_not_reported() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn count(text: &str, path: &Path) -> usize {\n    let all = std::fs::read_to_string(path).unwrap_or_default();\n    text.lines().count() + all.lines().count()\n}\n",
    )]);

    assert!(fixture.findings(&Fixture::config()).is_empty());
}

/// The escape is local, so the rule stays blunt and the one correct site says
/// why it is correct.
#[test]
fn an_allowance_clears_a_site() {
    let fixture = Fixture::new(&[
        (
            "crates/app/src/server.rs",
            "fn serve(stream: UnixStream) {\n    for line in BufReader::new(stream).lines() { // riode-lint: allow(unbounded-read): a socket we own\n        handle(line);\n    }\n}\n",
        ),
        (
            "crates/app/src/pipe.rs",
            "fn read(reader: File) {\n    for line in BufReader::new(reader).lines() {\n        handle(line);\n    }\n}\n",
        ),
    ]);

    let findings = fixture.findings(&Fixture::config());

    assert_eq!(findings.len(), 1);
    assert!(findings[0].1.starts_with("crates/app/src/pipe.rs:"));
}
