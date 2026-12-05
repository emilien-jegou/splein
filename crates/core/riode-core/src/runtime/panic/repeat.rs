// Responsibility: The narration ledger — how often each failure has been filed, and which
// occurrence of it is worth a line on the terminal.

use super::super::incident::{Incident, IncidentKind};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

/// How many distinct failures the ledger counts before it stops counting.
///
/// The registry keeps at most 64 distinct incidents, so a ledger that has seen
/// more than that is watching a runaway: a loop failing with fresh payload text
/// every iteration, which routinely embeds user data (`{path}` did not parse).
/// Past the limit nothing more is narrated; the registry still counts.
const TRACKED: usize = 64;

/// What the terminal should say about this occurrence.
pub(super) enum Occasion {
    /// The first time this failure has been filed: the whole block.
    First,
    /// Still happening, at a moment worth one line: `×412`.
    Milestone(usize),
    /// Everything in between: the registry counts it and the terminal stays quiet.
    Silent,
}

/// The key repeats collapse on — the incident's own, so the ledger and the registry
/// can never disagree about what "the same failure" means.
type Key = (IncidentKind, u64, &'static str, String, String);

fn ledger() -> &'static Mutex<FxHashMap<Key, usize>> {
    static LEDGER: OnceLock<Mutex<FxHashMap<Key, usize>>> = OnceLock::new();
    LEDGER.get_or_init(|| Mutex::new(FxHashMap::default()))
}

/// Counts this occurrence and says what to do about it.
///
/// The count is the ledger's own rather than the incident's `count` field, because
/// the renderer may not assume anything about the installed [`Sink`](super::super::incident::Sink):
/// a sink that forwards everything and collapses nothing reports `count: 1` for
/// every occurrence, which would narrate a per-frame panic per frame. Owning the
/// count is also what makes the repeat milestone possible at all — the terminal
/// needs to know how many it has *not* shown.
pub(super) fn occasion(incident: &Incident) -> Occasion {
    let key = incident.key();
    let mut ledger = ledger().lock();
    let Some(total) = ledger.get_mut(&key) else {
        if ledger.len() >= TRACKED {
            return Occasion::Silent;
        }
        ledger.insert(key, 1);
        return Occasion::First;
    };
    *total += 1;
    let total = *total;
    if milestone(total) {
        return Occasion::Milestone(total);
    }
    Occasion::Silent
}

/// The occurrences that get a line: the second, then every power of ten.
///
/// A panic loop prints once and then nothing, which is right for the dedupe and
/// invisible to whoever is watching the window. `2, 10, 100, 1000 …` is cheap
/// enough to be unconditional and dense enough that a live terminal shows the
/// failure is still happening.
fn milestone(total: usize) -> bool {
    if total == 2 {
        return true;
    }
    let mut power = 10;
    while power <= total {
        if power == total {
            return true;
        }
        power = power.saturating_mul(10);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_occurrence_is_the_block_and_the_rest_are_silent_until_a_milestone() {
        assert!(milestone(2));
        assert!(milestone(10));
        assert!(milestone(1000));
        assert!(!milestone(1));
        assert!(!milestone(3));
        assert!(!milestone(11));
        assert!(!milestone(999));
    }
}
