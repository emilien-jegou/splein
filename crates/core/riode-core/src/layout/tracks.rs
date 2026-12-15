// Responsibility: A container's tracks resolved to edges — the geometry bands, spans and explicit
// coordinates all read.

//! Tracks allocate, children occupy.
//!
//! The band path used to allocate the *children* and call the result a column, so a track list
//! stated a count and nothing else. This module is the missing half: a track list becomes a stack
//! of edges, once per container per pass, and every cell is then placed into an edge it did not
//! negotiate.
//!
//! Three rules the code below is the whole of:
//!
//! - **`fill` carries no content floor.** A weighted track divides the space left after the
//!   explicit tracks and the gaps. Nothing a child measures moves a track, which is why a track and
//!   a `clamp` are the only two ways to ask for a bound.
//! - **A bound is honoured, and what it does not take goes back.** An entry that reaches its ceiling
//!   stops growing, an entry whose floor is above its share takes the floor, and either way the
//!   remainder is re-divided among the entries still free to move. One loop, in
//!   [`bounded_share`].
//! - **A track overflows rather than shrinks.** A container narrower than its tracks paints past its
//!   box; a `fit` track is not silently squeezed, because a squeezed `fit` is a size nobody
//!   authored. Overflow's own contract is `roadmap/layout-solver.md`.
//!
//! An axis nobody bounded divides nothing: `fill` and `clamp` read their content there, a percentage
//! reads the zero the rest of the engine gives it, and a written count still expands — only
//! `repeat(auto, …)` needed the space, and [`TrackList::expanded`] answers one track without it.

use smallvec::SmallVec;

use super::allocate_main::bounded_share;
use super::imports::*;
use super::intrinsics::Intrinsics;

/// A resolved track stack: where each track starts, how wide it is, and the gap between them.
///
/// Three arrays rather than one, because a stack is three facts and every attempt to derive one from
/// another has to re-add or re-subtract the gap — which is how a `size` that included the gap after
/// it, and an `edges[1]` that was the *end* of track zero, both shipped in one array. The starts are
/// cumulative so a `span` cannot drift by a fraction per track, and they are plain logical px, not
/// rounded: the frame is laid out in floats exactly as everything else is, and rounding here would
/// put a half-pixel edge in the tree that the renderer then has to undo.
#[derive(Clone, Debug)]
pub(crate) struct Resolved {
    /// `tracks + 1` starts. `starts[0]` is where the stack begins — so a `justify` offset is part of
    /// the geometry rather than a second number every reader has to remember to add — and
    /// `starts[len]` is where it ends.
    starts: SmallVec<[f32; 8]>,
    /// One cell per track, gaps excluded.
    sizes: SmallVec<[f32; 8]>,
    /// The space between two tracks, the distribution's extra included.
    gap: f32,
}

impl Resolved {
    /// How many tracks the stack holds.
    pub(crate) fn len(&self) -> usize {
        self.sizes.len()
    }

    /// Where track `track` starts. One past the last track is where the stack ends.
    pub(crate) fn start(&self, track: usize) -> f32 {
        self.starts.get(track).copied().unwrap_or(0.0)
    }

    /// How wide track `track` is: its cell, not its cell plus the gap after it.
    pub(crate) fn size(&self, track: usize) -> f32 {
        self.sizes.get(track).copied().unwrap_or(0.0)
    }

    /// How wide `count` tracks from `start` are, gaps between them included — the extent a `span`
    /// gives an item that covers them, and `size(start)` for a count of one.
    pub(crate) fn span(&self, start: usize, count: usize) -> f32 {
        let last = start.saturating_add(count).min(self.len());
        if last <= start {
            return 0.0;
        }
        let cells: f32 = self.sizes[start..last].iter().sum();
        cells + self.gap * (last - start - 1) as f32
    }
}

/// What a container offers the tracks, gathered once so the resolve's parameters do not have to be
/// threaded through five call sites one argument at a time.
pub(crate) struct TrackInput<'a> {
    /// The window, for the `vw` family.
    pub(crate) window: (f32, f32),
    /// The content-box extent on this axis. `None` — nobody bounded it.
    pub(crate) available: Option<f32>,
    /// The gap between tracks, on this axis.
    pub(crate) gap: f32,
    /// The content each `fit` track reads, index-aligned with the expanded tracks.
    ///
    /// Three readings of one child, because content has two ends and a middle: a `fit` track reads
    /// the middle, `fit(min)` the low end and `fit(max)` the high one. A reading the caller did not
    /// take falls back to the middle (`intrinsics::Intrinsics`), so a list that names no end costs
    /// one measurement per child.
    pub(crate) intrinsic: Intrinsics<'a>,
    /// Where the stack sits when the tracks leave space over.
    pub(crate) distribution: Distribution,
}

/// The container's tracks, resolved against what it can offer them.
pub(crate) fn resolve(expanded: &[Track], input: TrackInput<'_>) -> Resolved {
    let gap = input.gap.max(0.0);
    if expanded.is_empty() {
        return Resolved {
            starts: SmallVec::from_slice(&[0.0]),
            sizes: SmallVec::new(),
            gap,
        };
    }
    let count = expanded.len();
    let gaps = (count - 1) as f32 * gap;

    let mut sizes: SmallVec<[f32; 8]> = SmallVec::with_capacity(count);
    let mut weights: SmallVec<[f32; 8]> = SmallVec::with_capacity(count);
    let mut floors: SmallVec<[f32; 8]> = SmallVec::with_capacity(count);
    let mut ceilings: SmallVec<[f32; 8]> = SmallVec::with_capacity(count);
    for (index, track) in expanded.iter().enumerate() {
        let described = describe(track, &input, index);
        sizes.push(described.size);
        weights.push(described.weight);
        floors.push(described.floor);
        ceilings.push(described.ceiling);
    }
    let weight_sum: f32 = weights.iter().sum();

    // The space the weighted tracks divide, once the explicit ones and the gaps are taken out.
    // `used` is what a distribution has to work with: on a bounded axis it is the container's
    // extent, and on an indefinite one it is the stack's own total, so nothing is distributed.
    let used = match input.available {
        Some(available) => {
            let explicit: f32 = (0..count)
                .filter(|index| weights[*index] <= 0.0)
                .map(|index| sizes[index])
                .sum();
            let space = (available - gaps - explicit).max(0.0);
            if weight_sum > 0.0 {
                for (index, share) in bounded_share(space, &weights, &floors, &ceilings)
                    .iter()
                    .enumerate()
                {
                    if weights[index] > 0.0 {
                        sizes[index] = *share;
                    }
                }
                close_remainder(&mut sizes, &weights, space);
            }
            available
        }
        None => {
            // An indefinite axis divides nothing. A weighted track reads its content, held inside
            // whatever bounds it stated — which is the whole of the indefinite-space rule here.
            for index in 0..count {
                if weights[index] > 0.0 {
                    let intrinsic = intrinsic_at(&input, index, Intrinsic::Preferred);
                    sizes[index] = intrinsic.clamp(floors[index], ceilings[index]);
                }
            }
            sizes.iter().sum::<f32>() + gaps
        }
    };

    let free = (used - sizes.iter().sum::<f32>() - gaps).max(0.0);
    let (lead, between) = offsets(input.distribution, free, count, weight_sum);
    let gap = gap + between;
    let mut starts: SmallVec<[f32; 8]> = SmallVec::with_capacity(count + 1);
    let mut cursor = lead;
    starts.push(cursor);
    for (index, size) in sizes.iter().enumerate() {
        cursor += size;
        if index + 1 < count {
            cursor += gap;
        }
        starts.push(cursor);
    }
    Resolved { starts, sizes, gap }
}

/// Hands the float remainder of a division to the last track that could take it.
///
/// A share is `space * weight / weight_sum`, and six of them can sum a ten-thousandth of a pixel short
/// of the space they divided. That is not unallocated space — it is the division's own rounding — and
/// left where it lands it becomes a seam at the stack's last edge, at the same place every frame. So
/// the last weighted track takes it, which is deterministic and is what "ties in traversal order"
/// means when the remainder is finer than the rule can divide.
///
/// The window is deliberate: a shortfall wider than a hundredth of a pixel is space the bounds *did
/// not* hand out (a `clamp` ceiling, a `fit` track's content), and closing that would break the
/// ceiling the author stated. Only the arithmetic's own dust moves.
fn close_remainder(sizes: &mut [f32], weights: &[f32], space: f32) {
    const DUST: f32 = 0.01;
    let total: f32 = sizes.iter().sum();
    let short = space - total;
    if short <= 0.0 || short >= DUST {
        return;
    }
    if let Some(last) = (0..sizes.len()).rev().find(|index| weights[*index] > 0.0) {
        sizes[last] += short;
    }
}

/// What one axis is offered for a container: the extent to divide, the gap between tracks, and the
/// window a viewport-relative track reads.
///
/// One value rather than three arguments because the same three travel together through every
/// resolver in this module, and a caller that swaps `gap` for `extent` gets a plausible layout.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Offered {
    /// The content box on this axis, in logical px.
    pub(crate) extent: f32,
    /// The gap stated between tracks on this axis, already resolved.
    pub(crate) gap: f32,
    /// The window, for a `vw`/`vh`/`vmin`/`vmax` track.
    pub(crate) window: (f32, f32),
}

/// The tracks past a stated list — the *implicit* ones — resolved to their sizes.
///
/// A list sizes what it names; everything after its last entry is implicit, and content-sized unless
/// the container states `auto-rows=`/`auto-cols=`. That is the whole of the rule, and it is why this
/// takes the implicit bands' own readings: the default *is* the middle one.
///
/// The stated tracks are taken out first, so a weighted implicit track divides what is left rather
/// than the whole content box — `auto-rows="fill"` means "an equal share of what the rows above did
/// not use". One call for all of them, because that share is one division: resolving them one at a
/// time would hand each band the whole remainder.
pub(crate) fn implicit(
    track: Option<&Track>,
    intrinsic: Intrinsics<'_>,
    stated_total: f32,
    offered: Offered,
) -> SmallVec<[f32; 8]> {
    let Offered {
        extent,
        gap,
        window,
    } = offered;
    let count = intrinsic.len();
    if count == 0 {
        return SmallVec::new();
    }
    let Some(track) = track else {
        return (0..count)
            .map(|index| intrinsic.at(index, Intrinsic::Preferred).max(0.0))
            .collect();
    };
    // The gap before the first implicit track is a gap like any other, and it belongs to the stated
    // stack rather than to the share.
    let before = if stated_total > 0.0 {
        gap.max(0.0)
    } else {
        0.0
    };
    let available = extent
        .is_finite()
        .then(|| (extent - stated_total - before).max(0.0));
    let expanded = vec![track.clone(); count];
    let resolved = resolve(
        &expanded,
        TrackInput {
            window,
            available,
            gap,
            intrinsic,
            // Already placed: the implicit stack follows the stated one, so there is nothing left to
            // distribute and distributing again would move it.
            distribution: Distribution::Start,
        },
    );
    (0..count).map(|index| resolved.size(index)).collect()
}

/// Whether a track sizes itself from the content that lands in it, at a given reading of it.
///
/// A `fit` track reads the preferred size and only that; the two words that name an end read that
/// end; and a `clamp` with a `fit` floor reads the preferred size, because the floor of a weighted
/// track is the size its content settled at rather than an end of it.
pub(crate) fn reads_content(track: &Track, kind: Intrinsic) -> bool {
    matches!(
        (track, kind),
        (Track::Fit, Intrinsic::Preferred)
            | (Track::FitMin, Intrinsic::Min)
            | (Track::FitMax, Intrinsic::Max)
            | (
                Track::Clamp {
                    min: Floor::Fit,
                    ..
                },
                Intrinsic::Preferred
            )
    )
}

/// Whether any of these tracks reads the reading `kind`.
pub(crate) fn reads_any(tracks: &[Track], kind: Intrinsic) -> bool {
    tracks.iter().any(|track| asks_track(track, kind))
}

/// Whether one track reads the reading `kind`, a `repeat`'s sequence included — the question an
/// implicit track (`auto-rows=`/`auto-cols=`) asks about itself.
pub(crate) fn asks_track(track: &Track, kind: Intrinsic) -> bool {
    match track {
        Track::Repeat { tracks, .. } => reads_any(tracks, kind),
        track => reads_content(track, kind),
    }
}

/// Whether a stated list reads the reading `kind` — asked *before* any child is measured, so a list
/// that names no end of the content costs one measurement per child rather than three.
pub(crate) fn asks(list: &TrackList, kind: Intrinsic) -> bool {
    reads_any(list.tracks(), kind)
}

/// One track's four numbers.
struct Described {
    /// The size, for a track that allocates by stating one.
    size: f32,
    /// The share, for a track that allocates by weight. At most one of the two is meaningful.
    weight: f32,
    floor: f32,
    ceiling: f32,
}

fn fixed(size: f32) -> Described {
    Described {
        size: size.max(0.0),
        weight: 0.0,
        floor: 0.0,
        ceiling: 0.0,
    }
}

fn weighted(weight: f32, floor: f32, ceiling: f32) -> Described {
    Described {
        size: 0.0,
        weight,
        floor: floor.max(0.0),
        ceiling,
    }
}

fn intrinsic_at(input: &TrackInput<'_>, index: usize, kind: Intrinsic) -> f32 {
    input.intrinsic.at(index, kind)
}

fn describe(track: &Track, input: &TrackInput<'_>, index: usize) -> Described {
    let intrinsic = intrinsic_at(input, index, Intrinsic::Preferred);
    // A viewport unit resolves through the style's own rule, so `20vw` means one thing in the tree
    // whether it is written on a box or in a track list.
    if let Some(size) = size_of(track) {
        if let Size::Fixed(px) = size.resolve_viewport(input.window) {
            return fixed(px);
        }
    }
    match track {
        Track::Fixed(px) => fixed(*px),
        // A percentage of an axis nobody bounded is the zero the rest of the engine gives it.
        Track::Percent(ratio) => fixed(input.available.unwrap_or(0.0) * ratio),
        // The three readings of one measurement: `fit` is the middle, and the two words that name an
        // end read the same content measured against nothing (`fit(max)`) or against its own
        // unbreakable stretches (`fit(min)`).
        Track::Fit => fixed(intrinsic),
        Track::FitMin => fixed(intrinsic_at(input, index, Intrinsic::Min)),
        Track::FitMax => fixed(intrinsic_at(input, index, Intrinsic::Max)),
        Track::Fill { weight } => weighted(f32::from(*weight), 0.0, f32::INFINITY),
        Track::Clamp { min, weight, max } => {
            let floor = match min {
                Floor::Px(px) => *px,
                Floor::Fit => intrinsic,
            };
            weighted(f32::from(*weight), floor, *max)
        }
        // `min`/`max` bound one length by another, so they resolve to a number before any allocation:
        // `min(25%, 280)` is a 280 px track on a wide axis and a quarter of it on a narrow one.
        Track::Min(a, b) => fixed(axis_px(a, input).min(axis_px(b, input))),
        Track::Max(a, b) => fixed(axis_px(a, input).max(axis_px(b, input))),
        // An expanded list carries no `repeat`, and every viewport unit was answered above. A
        // caller that hands over an unexpanded list gets a content-sized track rather than a panic:
        // the count is the only thing a `repeat` states, and this pass is past counting.
        Track::Repeat { .. } | Track::Vw(_) | Track::Vh(_) | Track::Vmin(_) | Track::Vmax(_) => {
            fixed(intrinsic)
        }
    }
}

/// A track's own length against the space it is given: the subset `min`/`max` and a percentage
/// resolve to, and the numbers a bound compares.
///
/// An axis nobody bounded answers `0` for a percentage — the same reading the percentage arm of
/// [`describe`] gives — and a non-length answers `0` too, which the grammar refuses before it can
/// reach here.
fn axis_px(track: &Track, input: &TrackInput<'_>) -> f32 {
    match track {
        Track::Fixed(px) => *px,
        Track::Percent(ratio) => input.available.unwrap_or(0.0) * ratio,
        Track::Vw(_) | Track::Vh(_) | Track::Vmin(_) | Track::Vmax(_) => {
            match size_of(track).map(|size| size.resolve_viewport(input.window)) {
                Some(Size::Fixed(px)) => px,
                _ => 0.0,
            }
        }
        Track::Min(a, b) => axis_px(a, input).min(axis_px(b, input)),
        Track::Max(a, b) => axis_px(a, input).max(axis_px(b, input)),
        _ => 0.0,
    }
}

/// The `Size` a viewport-unit track stands for, so one function owns the window arithmetic.
fn size_of(track: &Track) -> Option<Size> {
    match track {
        Track::Vw(ratio) => Some(Size::Vw(*ratio)),
        Track::Vh(ratio) => Some(Size::Vh(*ratio)),
        Track::Vmin(ratio) => Some(Size::Vmin(*ratio)),
        Track::Vmax(ratio) => Some(Size::Vmax(*ratio)),
        _ => None,
    }
}

/// Computes the leading offset and the extra gap a distribution asks for, from the space the
/// tracks left over.
///
/// A weighted track already took the free space, so there is nothing to distribute and the answer
/// is zero — the same rule the item allocator follows.
fn offsets(distribution: Distribution, free: f32, count: usize, weight_sum: f32) -> (f32, f32) {
    if weight_sum > 0.0 || free <= 0.0 || count == 0 {
        return (0.0, 0.0);
    }
    match distribution {
        Distribution::Center => (free * 0.5, 0.0),
        Distribution::End => (free, 0.0),
        Distribution::SpaceBetween if count > 1 => (0.0, free / (count - 1) as f32),
        Distribution::Around => {
            let gap = free / count as f32;
            (gap * 0.5, gap)
        }
        Distribution::Evenly => {
            let gap = free / (count + 1) as f32;
            (gap, gap)
        }
        _ => (0.0, 0.0),
    }
}

#[cfg(test)]
#[path = "tracks_tests.rs"]
mod tests;
