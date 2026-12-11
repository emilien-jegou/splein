// Responsibility: The `from=` + `timeline=` pair — the two attribute values, the one value they
// lower to, and the refusal when only half was written.

//! A scroll-driven motion is a pair: the pose it starts from and the band of the reader's scrolling
//! that drives it.
//!
//! ```ignore
//! <g from="opacity 0 y 24" timeline="view entry 0% cover 40%" />
//! ```
//!
//! It is the enter's twin — `enter="opacity 0 y 24"` glides from the same pose over a clock, this
//! glides from it over scroll position — so the pose is the *phase* grammar and the band is the
//! *timeline* grammar. Both are parsed while compiling by the same crate parsers the element uses
//! at run time; the two cannot disagree.

use riode_core::dsl::ScrollTimeline;

/// Resolves the two attributes into the value the engine reads.
///
/// Half a declaration is not a declaration: `from=` with no band has no playhead, and a band with
/// no pose has nothing to seek. The macro refuses the pair at the literal; reaching here anyway (a
/// hand-built element) is said once and dropped, because a box that silently does nothing is the
/// hardest kind of bug to see.
pub(super) fn resolve(from: Option<String>, timeline: Option<String>) -> Option<ScrollTimeline> {
    match (from, timeline) {
        (Some(from), Some(timeline)) => ScrollTimeline::parse(&from, &timeline),
        (Some(from), None) => {
            warn_once(&format!(
                "riode: `from=\"{from}\"` declares a pose and no `timeline=` to drive it — the box \
                 will not animate"
            ));
            None
        }
        (None, Some(timeline)) => {
            warn_once(&format!(
                "riode: `timeline=\"{timeline}\"` names a band and no `from=` pose to seek — the \
                 box will not animate"
            ));
            None
        }
        (None, None) => None,
    }
}

/// Says a half-declaration once per process: a rebuilt element runs this on every frame, and a
/// warning per frame is a warning nobody reads.
fn warn_once(message: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!("{message}");
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
