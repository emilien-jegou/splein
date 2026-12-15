// Responsibility: The three measurements content has, gathered once per container — the numbers
// `fit`, `fit(min)` and `fit(max)` read out of the tracks that hold it.

//! Content has two ends and a middle, and a track names the one it reads.
//!
//! - `fit(min)` — the narrowest the content can be without breaking. For a run of text, its longest
//!   unbreakable stretch, which is the same number the shrink floor uses.
//! - `fit` — the size it settles at in the space it is offered. This is the reading every caller had
//!   before the other two existed, so a caller that measures one number keeps working unchanged.
//! - `fit(max)` — all of it, with nothing wrapping it.
//!
//! Three measurements of one child is three measurements of the same subtree, so a container takes
//! the two extra ones **only when a track names them** ([`asks`]). A caller states the readings it
//! took in [`Offers`], an absent reading falls back to the preferred one, and a `fit(max)` track in a
//! container that never measured a maximum therefore sizes itself from the preferred measurement
//! rather than from a zero — a wrong number is a wrong number, but a zero is a collapsed box.
//!
//! The spread is the rule the tracks have always used, applied once per reading: an item covering
//! `n` tracks offers `(its own size − the gaps inside it) / n` to each of the tracks that read their
//! content, and nothing to the ones that allocate by stating a size or a weight.

use smallvec::SmallVec;

use super::imports::*;
use super::tracks::{reads_any, reads_content};

/// What a container's tracks may read: one entry per expanded track, per reading taken.
///
/// A reading nobody took is absent rather than zero, and [`at`](Self::at) answers the preferred one
/// in its place: a container that never measured a maximum still sizes its `fit(max)` track, from the
/// middle reading, rather than collapsing it to nothing.
#[derive(Clone, Copy)]
pub(crate) struct Intrinsics<'a> {
    min: Option<&'a [f32]>,
    preferred: &'a [f32],
    max: Option<&'a [f32]>,
}

impl<'a> Intrinsics<'a> {
    /// The three readings, as measured. `None` — that end of the content was not measured.
    pub(crate) fn new(
        min: Option<&'a [f32]>,
        preferred: &'a [f32],
        max: Option<&'a [f32]>,
    ) -> Self {
        Self {
            min,
            preferred,
            max,
        }
    }

    /// How many tracks the readings cover.
    pub(crate) fn len(&self) -> usize {
        self.preferred.len()
    }

    /// One track's reading, by which end of the content the track named.
    pub(crate) fn at(&self, index: usize, kind: Intrinsic) -> f32 {
        let values = match kind {
            Intrinsic::Min => self.min.unwrap_or(self.preferred),
            Intrinsic::Max => self.max.unwrap_or(self.preferred),
            Intrinsic::Preferred => self.preferred,
        };
        values.get(index).copied().unwrap_or(0.0).max(0.0)
    }
}

/// What each placed child offers the tracks it covers, one entry per child per reading taken.
pub(crate) struct Offers<'a> {
    pub(crate) min: Option<&'a [f32]>,
    pub(crate) preferred: &'a [f32],
    pub(crate) max: Option<&'a [f32]>,
}

/// The readings one container's tracks read, owned because they are derived in this pass.
pub(crate) struct Measured {
    min: Option<SmallVec<[f32; 8]>>,
    preferred: SmallVec<[f32; 8]>,
    max: Option<SmallVec<[f32; 8]>>,
}

impl Measured {
    /// The three readings, when each was taken.
    pub(crate) fn new(
        min: Option<SmallVec<[f32; 8]>>,
        preferred: SmallVec<[f32; 8]>,
        max: Option<SmallVec<[f32; 8]>>,
    ) -> Self {
        Self {
            min,
            preferred,
            max,
        }
    }

    /// The readings, borrowed for the resolve that consumes them.
    pub(crate) fn as_intrinsics(&self) -> Intrinsics<'_> {
        Intrinsics::new(self.min.as_deref(), &self.preferred, self.max.as_deref())
    }
}

/// Spreads each child's reading over the content-reading tracks it covers.
///
/// `places` is one `(main track, main span)` pair per child, and the two come from different passes —
/// the cell from `super::grid::plan`, the size from the child's own measurement — which is why they
/// are separate arguments rather than one record.
pub(crate) fn spread(
    expanded: &[Track],
    places: &[(usize, usize)],
    offers: Offers<'_>,
    gap: f32,
) -> Measured {
    let mut measured = Measured {
        min: None,
        preferred: spread_one(
            expanded,
            places,
            offers.preferred,
            Intrinsic::Preferred,
            gap,
        ),
        max: None,
    };
    // The two ends are read only when a track names one, so a container that states `fit` and `fill`
    // pays for exactly one measurement per child.
    if reads_any(expanded, Intrinsic::Min) {
        if let Some(values) = offers.min {
            measured.min = Some(spread_one(expanded, places, values, Intrinsic::Min, gap));
        }
    }
    if reads_any(expanded, Intrinsic::Max) {
        if let Some(values) = offers.max {
            measured.max = Some(spread_one(expanded, places, values, Intrinsic::Max, gap));
        }
    }
    measured
}

/// One reading, spread over the tracks that read it.
fn spread_one(
    expanded: &[Track],
    places: &[(usize, usize)],
    values: &[f32],
    kind: Intrinsic,
    gap: f32,
) -> SmallVec<[f32; 8]> {
    let mut intrinsic: SmallVec<[f32; 8]> = SmallVec::from_elem(0.0, expanded.len().max(1));
    let gap = gap.max(0.0);
    for (index, &(main, span)) in places.iter().enumerate() {
        let own = values.get(index).copied().unwrap_or(0.0);
        let spread = (own - gap * span.saturating_sub(1) as f32).max(0.0);
        let readers: SmallVec<[usize; 4]> = (main..main + span)
            .filter(|track| {
                expanded
                    .get(*track)
                    .is_some_and(|track| reads_content(track, kind))
            })
            .collect();
        if readers.is_empty() {
            continue;
        }
        let share = spread / readers.len() as f32;
        for track in readers {
            intrinsic[track] = intrinsic[track].max(share);
        }
    }
    intrinsic
}
