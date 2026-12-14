// Responsibility: The `cols=`/`rows=` vocabulary — the track list, its expansion, and the count a
// `repeat(auto, …)` derives.

//! What a container states about its tracks, before any of them has a width.
//!
//! The words themselves are `riode_grammar::track`'s, re-exported here rather than mirrored: a
//! second enum with the same shapes is how the attribute and the run-time reader start disagreeing
//! about what `clamp(180, fill, 320)` states. Core owns the *resolution* — how many tracks the list
//! states and, in `layout::tracks`, where each one sits.
//!
//! Two rules live here and nowhere else:
//!
//! - **A written count never needs the space.** `cols=3` is three tracks whether or not anybody
//!   bounded the axis, which is what lets `rows=3` partition an auto-height column.
//! - **A derived count does.** `repeat(auto, …)` divides the content box by the repeated track's own
//!   floor, so without one it answers a single track instead of guessing.
//!
//! `fold` is not a track: it stays the item-side ceiling (`w="fold"`), and a track that wants one
//! writes `clamp(<floor>, fill, <ceiling>)`.

use std::sync::Arc;

use super::narrow::{self, Rounding};
use super::units::Px;

/// A track, as the `cols=`/`rows=` grammar names it.
///
/// Re-exported rather than mirrored: the vocabulary is `riode_grammar::track`'s, and a second enum
/// with the same shapes is how the attribute and the run-time reader start disagreeing about
/// what `clamp(180, fill, 320)` states. Core owns the *resolution*, not the words.
///
/// It is public because the lowering needs it: a `cols="200pt | fill"` literal becomes a `TrackList`
/// of these while the caller compiles, which is the whole reason the grammar is not read at run
/// time. An author states a list as a count or a string and never names a track.
pub use riode_grammar::track::{Floor, Repeat, Track};

/// The `cols=`/`rows=` vocabulary: the tracks a container partitions its children into.
///
/// Only the **count** is consumed today — a container buckets its children into bands of that many
/// cells and each cell sizes itself. Allocating the tracks' own widths is
/// `roadmap/layout-dsl.md`'s p2 item; until it lands a list whose tracks differ states its count
/// and nothing more.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackList(Arc<[Track]>);

impl TrackList {
    /// A list of tracks, as the lowering builds it.
    ///
    /// The grammar never yields an empty list, and a hand-built one answers [`count`](Self::count)
    /// of one rather than laying anything out zero-wide.
    pub fn new(tracks: Vec<Track>) -> Self {
        Self(Arc::from(tracks))
    }

    /// The tracks, in order.
    pub fn tracks(&self) -> &[Track] {
        &self.0
    }

    /// The tracks in main-axis order, every `repeat` flattened against the space it is given.
    ///
    /// This is what the layout pass reads: `repeat` is a spelling, not a track, so nothing
    /// downstream has a `repeat` arm. `available` is `None` on an axis nobody bounded — a written
    /// count still expands, because it never needed the space, and a `repeat(auto, …)` cannot be
    /// derived without one and answers a single track.
    pub fn expanded(&self, available: Option<f32>, gap: f32) -> Vec<Track> {
        let mut out = Vec::with_capacity(self.0.len());
        for track in self.0.iter() {
            match track {
                Track::Repeat {
                    count: Repeat::Exactly(count),
                    tracks,
                } => {
                    for _ in 0..*count {
                        out.extend(tracks.iter().cloned());
                    }
                }
                Track::Repeat {
                    count: Repeat::Auto,
                    tracks,
                } => {
                    // The grammar refuses `repeat(auto, …)` without a track, and one whose floor
                    // is unstatable, so there is always exactly one sequence member here.
                    let times = match (tracks.first(), available) {
                        (Some(repeated), Some(space)) => auto_count(repeated, space, gap),
                        _ => 1,
                    };
                    for _ in 0..times {
                        out.extend(tracks.iter().cloned());
                    }
                }
                _ => out.push(track.clone()),
            }
        }
        out
    }

    /// How many tracks this list states against `available` main-axis space.
    pub fn count(&self, available: Px, gap: f32) -> usize {
        self.expanded(Some(available.get()), gap).len().max(1)
    }
}

/// The track count a `repeat(auto, …)` resolves to: as many copies of `track`'s minimum as fit.
///
/// The space is the **content box**, so padding and every explicit neighbour have already been
/// subtracted by the caller, and the count recomputes every layout pass — the container sizes
/// itself, so a `fill` parent of unknown width works and a resize reflows.
fn auto_count(track: &Track, available: f32, gap: f32) -> usize {
    let Some(minimum) = minimum_of(track, available) else {
        return 1;
    };
    // An unbounded content width is not a `Px`, so it saturates to zero and the floor below answers
    // one track.
    let minimum = Px::from(minimum).at_least(1.0).get();
    narrow::len(
        f64::from(available.max(0.0) + gap) / f64::from(minimum + gap),
        Rounding::Floor,
    )
    .max(1)
}

/// The floor a repeated track contributes: a length, or a percentage of the space it is given.
///
/// `None` is unreachable from a parsed value — the grammar refuses a repeated track with no floor,
/// and a viewport unit is not one, because the count divides the *content box* and a share of the
/// window is not an answer to that. A hand-built list answers one track rather than a count derived
/// from a floor it never stated.
fn minimum_of(track: &Track, available: f32) -> Option<f32> {
    match track {
        Track::Fixed(px) => Some(*px),
        Track::Percent(ratio) => Some(available.max(0.0) * ratio),
        Track::Clamp {
            min: Floor::Px(px), ..
        } => Some(*px),
        // A bound of two lengths is one of them, resolved: `repeat(auto, min(180, 25%))` states the
        // same floor the layout pass would give the track.
        Track::Min(a, b) => Some(length_of(a, available)?.min(length_of(b, available)?)),
        Track::Max(a, b) => Some(length_of(a, available)?.max(length_of(b, available)?)),
        _ => None,
    }
}

/// A track's length against the space it is given — the subset a bound may state.
///
/// `None` for anything else, viewport units included: the count divides the **content box**, and a
/// share of the window is not an answer to that question.
fn length_of(track: &Track, available: f32) -> Option<f32> {
    match track {
        Track::Fixed(px) => Some(*px),
        Track::Percent(ratio) => Some(available.max(0.0) * ratio),
        Track::Min(a, b) => Some(length_of(a, available)?.min(length_of(b, available)?)),
        Track::Max(a, b) => Some(length_of(a, available)?.max(length_of(b, available)?)),
        _ => None,
    }
}

impl From<u32> for TrackList {
    /// A bare count: that many equally weighted tracks, which is what `cols=3` states.
    fn from(count: u32) -> Self {
        Self(Arc::from(vec![
            Track::Fill { weight: 1 };
            count.max(1) as usize
        ]))
    }
}

impl std::str::FromStr for TrackList {
    type Err = String;

    /// The `cols=`/`rows=` **expression**, read as a value — the same parser the attribute uses.
    ///
    /// A string is a list of tracks, and every bare number in it is a length in px, so `"200"` is one
    /// 200 px track. The *count* is the other door: [`TrackList::from`]`(3u32)`, which is what the
    /// attribute's unquoted integer literal reaches. One number, one meaning, whichever of the two a
    /// caller picks.
    ///
    /// The previous pair of implementations disagreed about the refusals — the run-time one accepted
    /// a non-finite repeat minimum the attribute refused — so a string in a theme file could build a
    /// layout the compiler would have rejected at the literal. One parser now.
    fn from_str(s: &str) -> Result<Self, String> {
        riode_grammar::track::parse(s)
            .map(|tracks| Self(Arc::from(tracks)))
            .map_err(|error| error.to_string())
    }
}

crate::impl_from_string_via_str!(TrackList);

impl From<&str> for TrackList {
    /// A malformed list is a dev failure, never a silent count: it panics in debug and lays the
    /// children out in one track in release. Silently guessing a partition is how a wrapped list
    /// reads as a layout bug.
    fn from(s: &str) -> Self {
        match s.parse::<TrackList>() {
            Ok(tracks) => tracks,
            Err(message) => {
                debug_assert!(false, "invalid tracks `{s}`: {message}");
                TrackList::from(1u32)
            }
        }
    }
}
