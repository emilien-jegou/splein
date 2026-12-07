// Responsibility: The incident's two reading surfaces — a pasteable report for a bug ticket, and
// the totals a suite asserts on and an exit prints.

use super::sink::incidents;
use super::value::Incident;

impl Incident {
    /// The whole failure as one pasteable block, for a bug report.
    ///
    /// [`Self::headline`] is the one line an overlay row or a log wants; this is the one a human
    /// wants after the terminal scrolled, so it carries every coordinate the incident holds —
    /// including [`Self::detail`], which is where the hook's stack went and which nothing else
    /// prints once the block is gone.
    pub fn report(&self) -> String {
        let repeats = if self.count > 1 {
            format!(" ×{}", self.count)
        } else {
            String::new()
        };
        let mut out = format!(
            "riode incident {id} — {kind}{repeats}\n  site    {site}\n  message {message}\n  run     {run}",
            id = self.id,
            kind = self.kind.label(),
            site = self.site.describe(),
            message = self.message,
            run = self.run,
        );
        if !self.site.origin.is_empty() {
            out.push_str(&format!("\n  origin  {}", self.site.origin));
        }
        if !self.site.thread.is_empty() {
            out.push_str(&format!("\n  thread  {}", self.site.thread));
        }
        if let Some(detail) = &self.detail {
            out.push_str("\n\n");
            out.push_str(detail.trim_end());
        }
        out
    }
}

/// How many distinct failures the registry holds, and how many occurrences they account for.
///
/// The pair a summary states: `(3, 412)` is three bugs that between them cost 412 frames.
pub fn totals() -> (usize, usize) {
    let held = incidents();
    (held.len(), held.iter().map(|incident| incident.count).sum())
}

/// The one line an exit prints, or `None` when nothing was swallowed.
///
/// Exists because the incident block is printed when the failure happens — often thousands of
/// frames and a scrollback ago. A run that ends silently reads as a clean run.
pub fn summary() -> Option<String> {
    let (distinct, total) = totals();
    (distinct > 0).then(|| {
        format!("riode: {distinct} distinct failure(s), {total} total — see the incident blocks above")
    })
}

/// Fails the calling test if anything at all landed in the registry.
///
/// The point of the registry is that a swallowed panic is *invisible*: the frame keeps the last
/// good scene, the component renders nothing, and a suite that only asserts on what it expected to
/// see passes. This is the assertion that makes the invisible failure loud by default — call it at
/// the end of a test that exercises a path which is allowed to degrade, so degrading instead of
/// panicking is still noticed.
///
/// # Panics
///
/// When the registry is not empty, naming every incident it holds. That is the whole contract:
/// this is a test helper, not runtime policy.
pub fn assert_no_incidents() {
    let held = incidents();
    assert!(
        held.is_empty(),
        "{} incident(s) were swallowed and nobody noticed:\n\n{}",
        held.len(),
        held.iter()
            .map(Incident::report)
            .collect::<Vec<_>>()
            .join("\n\n")
    );
}

#[cfg(test)]
mod report_tests {
    use super::super::{install_sink, note, IncidentKind, Registry};
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_report_carries_the_stack_and_every_coordinate() {
        let incident = Incident::panic(
            super::super::Site {
                boundary: "component",
                chain: "frame > component `Card`".to_string(),
                origin: "src/view.rs:71:5".to_string(),
                location: "src/view.rs:88:9".to_string(),
                thread: "main".to_string(),
            },
            "called `Option::unwrap()` on a `None` value",
        )
        .with_detail("   0: riode::frame\n   1: riode::pass");
        let report = incident.report();
        assert!(report.contains("component"),
            "the site names the boundary: {report}");
        assert!(
            report.contains("frame > component `Card` at src/view.rs:88:9"),
            "the chain and the line that gave up: {report}"
        );
        assert!(report.contains("src/view.rs:71:5"), "and the caller: {report}");
        assert!(report.contains("0: riode::frame"), "and the captured stack: {report}");
    }

    /// The gate the policy asks for: a swallowed failure fails the suite unless the test says it
    /// expected one. Both halves run against an installed spy registry, so the process-wide one is
    /// untouched.
    #[test]
    fn the_assertion_names_what_was_swallowed() {
        let _serial = super::super::serial();
        let spy: Arc<dyn super::super::Sink> = Arc::new(Registry::new());
        let previous = install_sink(Arc::clone(&spy));
        assert!(totals() == (0, 0), "a fresh registry holds nothing");
        assert!(summary().is_none(), "and an empty run says nothing on exit");

        note(IncidentKind::Gpu, "present", "validation error");
        note(IncidentKind::Gpu, "present", "validation error");
        assert_eq!(totals(), (1, 2), "one distinct failure, twice");
        let line = summary().expect("a dirty run summarises");
        assert!(line.contains('1') && line.contains('2'), "{line}");

        install_sink(previous);
    }
}
