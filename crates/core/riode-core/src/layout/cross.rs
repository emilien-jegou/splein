// Responsibility: Stacks a wrapped flow's cross axis — the stated track list, the implicit tracks past
// it, and `content=`'s distribution.

//! On this axis the bands *are* the items, which is why the two responsibilities meet here: a stated
//! list resolves against the bands' own heights (`fit` reads the taller of them), and `content=` is
//! the track distribution itself rather than a second pass over it. Everything past the last stated
//! track is implicit — content-sized unless `auto-rows=`/`auto-cols=` says the size they all take.

use smallvec::SmallVec;

use super::bands::Band;
use super::imports::*;
use super::intrinsics::Measured;
use super::tracks::{asks, asks_track, implicit, resolve, Offered, Resolved, TrackInput};

/// The bands of a container with a stated cross-axis list.
///
/// `content=` is the distribution baked into the edges, because on this axis the bands *are* the
/// items — the same reading `justify` has on the other one. Everything the track resolve does then
/// applies unchanged: a written count needs no extent, `fill` divides what is left, a `fit` track is
/// the natural height of the tallest band landing in it.
pub(crate) fn cross_tracks(
    list: &TrackList,
    bands: &[Band],
    offered: Offered,
    distribution: Option<Distribution>,
) -> Resolved {
    let Offered {
        extent,
        gap,
        window,
    } = offered;
    let available = extent.is_finite().then_some(extent);
    let expanded = list.expanded(available, gap);
    let readings = readings(
        bands,
        asks(list, Intrinsic::Min),
        asks(list, Intrinsic::Max),
    );
    resolve(
        &expanded,
        TrackInput {
            window,
            available,
            gap,
            intrinsic: readings.as_intrinsics(),
            distribution: distribution.unwrap_or(Distribution::Start),
        },
    )
}

/// The three readings of every band, gathered from the bands themselves.
///
/// A band measures the two ends of its content only when a cross track names one, so asking here is
/// the other half of the same decision `bands::band` makes: both read it from the container's track
/// list, and neither can be asked for a number the other did not take.
fn readings(bands: &[Band], min: bool, max: bool) -> Measured {
    let pick = |read: fn(&Band) -> f32, taken: bool| {
        taken.then(|| bands.iter().map(read).collect::<SmallVec<[f32; 8]>>())
    };
    Measured::new(
        pick(|band| band.min, min),
        bands.iter().map(|band| band.natural).collect(),
        pick(|band| band.max, max),
    )
}

/// The cross-axis stack for a container, the lead before its first band, and the extra gap its
/// `content=` opens between bands.
///
/// The three answers are one question, and both paths ask it: a stack (when cross-axis tracks are
/// stated) owns the bands' spans and already carries the distribution in its edges, and without one
/// the distribution offsets a content-sized stack instead. `(None, lead, between)` is the
/// content-sized path.
pub(crate) fn cross_layout(
    bands: &[Band],
    cross: Option<&TrackList>,
    offered: Offered,
    content: Option<Distribution>,
) -> (Option<Resolved>, f32, f32) {
    let Offered { extent, gap, .. } = offered;
    if let Some(list) = cross {
        return (Some(cross_tracks(list, bands, offered, content)), 0.0, 0.0);
    }
    let Some(distribution) = content else {
        return (None, 0.0, 0.0);
    };
    let stack: f32 = bands.iter().map(|band| band.outer()).sum::<f32>()
        + gap * bands.len().saturating_sub(1) as f32;
    let (lead, between) = distributed_stack(distribution, extent - stack, bands.len());
    (None, lead, between)
}

/// How many cross tracks the stated list resolved to. `0` — no list, so every band is implicit.
pub(crate) fn stated_len(stack: &Option<Resolved>) -> usize {
    stack.as_ref().map_or(0, Resolved::len)
}

/// The sizes of the bands past the stated cross tracks (`auto-rows=` / `auto-cols=`).
///
/// Empty when the container stated no implicit size, which is the default: past its list a band is
/// content-sized, and the placement loop falls back to the band's own extent. Otherwise one entry per
/// implicit band, and [`tracks::implicit`] owns the share — a length is itself, `fit` is the band's
/// natural size, and a weighted value divides what the stated tracks did not use.
pub(crate) fn implicit_bands(
    bands: &[Band],
    stack: Option<&Resolved>,
    track: Option<&Track>,
    offered: Offered,
) -> SmallVec<[f32; 8]> {
    let gap = offered.gap;
    let Some(track) = track else {
        return SmallVec::new();
    };
    let stated = stack.map_or(0, Resolved::len);
    if bands.len() <= stated {
        return SmallVec::new();
    }
    let tail = &bands[stated..];
    let readings = readings(
        tail,
        asks_track(track, Intrinsic::Min),
        asks_track(track, Intrinsic::Max),
    );
    // What the stated tracks used: their cells and the gaps between them. `tracks::implicit` adds
    // the one gap before the implicit stack, which is the boundary this sum stops short of.
    let used: f32 = stack.map_or(0.0, |stack| {
        (0..stack.len()).map(|index| stack.size(index)).sum::<f32>()
            + gap.max(0.0) * stack.len().saturating_sub(1) as f32
    });
    implicit(Some(track), readings.as_intrinsics(), used, offered)
}

/// Where a declared `content=` puts the band stack, and the extra gap it opens between bands.
fn distributed_stack(distribution: Distribution, free: f32, bands: usize) -> (f32, f32) {
    if bands == 0 {
        return (0.0, 0.0);
    }
    let free = free.max(0.0);
    match distribution {
        Distribution::Center => (free * 0.5, 0.0),
        Distribution::End => (free, 0.0),
        Distribution::SpaceBetween if bands > 1 => (0.0, free / (bands - 1) as f32),
        // The bands are the "items": `Around` divides the free space into one gap per band (half of
        // it leads), `Evenly` into one gap per band plus the trailing one.
        Distribution::Around => {
            let gap = free / bands as f32;
            (gap * 0.5, gap)
        }
        Distribution::Evenly => {
            let gap = free / (bands + 1) as f32;
            (gap, gap)
        }
        _ => (0.0, 0.0),
    }
}
