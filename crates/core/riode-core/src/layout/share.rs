// Responsibility: Resolves the band extents a group of siblings agreed to share, and publishes them.

//! Three cards in a row, and their buttons must sit at one Y whatever their titles' heights. No box
//! can answer that alone: the extents are a fact about the *group*, and the group is only visible to
//! the container the cards sit in. So this pass runs in the parent, once, before any child is placed:
//!
//! 1. **Gather.** Every child that names a sharing group joins that group, keyed by the name the
//!    author wrote. A member's bands are its own children's outer main extents, measured at the width
//!    the parent gives the member — which is why this runs after the tracks are resolved and not
//!    before.
//! 2. **Agree.** Band *i* of the group is the largest band *i* of its members. A member with fewer
//!    bands leaves the rest to the others; the list is as long as the longest member, so every member
//!    ends up exactly as tall as the tallest one.
//! 3. **Publish.** Each member is handed that list as if it had written `rows="40pt | 60pt | 24pt"`. From
//!    there nothing new runs: the band pass places the member's children in tracks of those extents,
//!    `items` aligns them inside, `content` distributes them, and `span` still counts cells.
//!
//! The pass is a no-op for the overwhelming majority of trees: a child that names nothing costs one
//! `Option` read, and a group nobody shares never measures anything.

use smallvec::SmallVec;

use super::desired::compute_child_desired;
use super::engine::classify_children;
use super::grid::Grid;
use super::imports::*;
use super::tracks::Resolved;

/// What the parent knows when it can answer a sharing group, gathered once.
pub(crate) struct SharePass<'a> {
    /// The parent's flow children, in authored order.
    pub(crate) normal: &'a [NodeId],
    /// The parent's own direction — the axis its children are laid out along.
    pub(crate) dir: Direction,
    /// Each child's resolved cross extent (`AxisPrep::cross_content`): the member's own size on the
    /// axis it does *not* stack along, which is the width a row-sharing member measures its rows at.
    pub(crate) cross: &'a [f32],
    /// The parent's resolved main-axis tracks, when it stated any.
    pub(crate) tracks: Option<&'a Resolved>,
    /// The occupancy plan that pairs with them.
    pub(crate) grid: Option<&'a Grid>,
}

/// One member's contribution: the outer extent of each of its bands, in order.
type Bands = SmallVec<[f32; 8]>;

/// Resolves every sharing group the parent's children state, and writes the result onto them.
///
/// A child that names nothing has any stale list cleared: a box that stops sharing has to go back to
/// its own content, and a list left behind would keep it stretched to a group it left.
pub(crate) fn publish(arena: &mut TreeArena, pass: SharePass<'_>) {
    let SharePass {
        normal,
        dir,
        cross,
        tracks,
        grid,
    } = pass;
    // The axis a member stacks along is the parent's *other* one: cards in a row stack rows.
    let banded = match dir {
        Direction::Horizontal => Direction::Vertical,
        Direction::Vertical => Direction::Horizontal,
    };
    let mut groups: Vec<(String, Vec<(NodeId, Bands)>)> = Vec::new();
    // Every child, so a member that stopped sharing is cleared rather than left stretched.
    for (index, &child) in normal.iter().enumerate() {
        let stated = arena.get(child).style.sharing.clone();
        if !stated.is_stated() {
            clear(arena, child);
            continue;
        }
        if let Some(name) = stated.misnamed(banded) {
            refuse(
                arena,
                child,
                format!(
                    "`{name}=` names the axis this box does not stack along: a `<col>` shares its \
                     rows (`share-rows`) and a `<row>` its columns (`share-cols`); it was ignored"
                ),
            );
            continue;
        }
        // The list the member's own `rows=`/`cols=` states wins: an author who wrote the extents has
        // already answered the group's question for this box, and two answers cannot both hold.
        if states_bands(arena, child, banded) {
            refuse(
                arena,
                child,
                "a box that shares its bands cannot also state them (`share-rows` beside `rows=`); \
                 the stated list was kept and the group list ignored",
            );
            continue;
        }
        let Some(extent) = member_extent(dir, index, cross, tracks, grid) else {
            refuse(
                arena,
                child,
                "a shared group needs a partitioned parent (`cols=` on a `<row>`): the members' \
                 width is what their bands are measured at, and a line nobody partitioned has not \
                 resolved one; the name was ignored",
            );
            continue;
        };
        let name = stated
            .group(banded)
            .expect("the misnamed arm returned above")
            .to_owned();
        let bands = member_bands(arena, child, banded, extent);
        match groups.iter_mut().find(|(existing, _)| *existing == name) {
            Some((_, members)) => members.push((child, bands)),
            None => groups.push((name, vec![(child, bands)])),
        }
    }
    for (_, members) in groups {
        let agreed = agree(&members);
        if members.len() < 2 {
            // A group of one shares with nobody: its own bands *are* the answer, and handing them
            // back would still be right — it is also what keeps three cards of one name and one card
            // alone from laying out differently for no visible reason.
            for (child, own) in members {
                write(arena, child, banded, own);
            }
            continue;
        }
        for (child, _) in members {
            write(arena, child, banded, agreed.clone());
        }
    }
}

/// Files why one member's sharing name was ignored, and puts the box back on its own content.
///
/// Silence is the one answer this must not give: a `share-rows` on a `<row>` looks exactly like a
/// group nobody answered, and the two are not the same fact.
fn refuse(arena: &mut TreeArena, child: NodeId, reason: impl Into<String>) {
    crate::runtime::incident::note(
        crate::runtime::incident::IncidentKind::Parse,
        "layout",
        reason,
    );
    clear(arena, child);
}

/// Band *i* of the group is the largest band *i* of its members, and the list is as long as the
/// longest member — a short member's tail is the others' to fill.
fn agree(members: &[(NodeId, Bands)]) -> Bands {
    let longest = members
        .iter()
        .map(|(_, bands)| bands.len())
        .max()
        .unwrap_or(0);
    let mut agreed: Bands = SmallVec::from_elem(0.0, longest);
    for (_, bands) in members {
        for (index, extent) in bands.iter().enumerate() {
            agreed[index] = agreed[index].max(*extent);
        }
    }
    agreed
}

/// One member's bands: the outer main extents of its own flow children, measured at `width`.
///
/// Only the children that occupy space take a band, and a band is a child's margin box — the same
/// quantity the allocator divides, so `gap` between them still comes from the member's own style.
fn member_bands(arena: &mut TreeArena, child: NodeId, banded: Direction, width: f32) -> Bands {
    // The width the member was given is its containing block, so a share in its padding is taken of
    // it; the bands are then measured inside the content box that leaves.
    let width = (width - arena.get(child).style.padding.horizontal(Some(width))).max(0.0);
    let members = classify_children(arena, child).normal;
    let mut bands: Bands = SmallVec::with_capacity(members.len());
    for member in members {
        let measured = match banded {
            // A column stacks heights: measure each child at the width the card was given.
            Direction::Vertical => {
                compute_child_desired(arena, member, Constraints::tight_width(width), None, None)
                    .height
                    .get()
            }
            // A row stacks widths, and a width may be relative to the row's own — so the probe is
            // bounded by the width the card has, and the height is nobody's business.
            Direction::Horizontal => compute_child_desired(
                arena,
                member,
                Constraints::loose(width, f32::INFINITY),
                Some(width),
                None,
            )
            .width
            .get(),
        };
        let margin = arena.get(member).style.margin.resolved(Some(width));
        let outer = match banded {
            Direction::Vertical => margin.vertical(None),
            Direction::Horizontal => margin.horizontal(None),
        };
        bands.push(measured + outer);
    }
    bands
}

/// The member's own **width**, which is the box its bands are measured inside.
///
/// Two ways to know it, and exactly one applies: a member of a `<row>` is as wide as the track the
/// row gave it, and a member of a `<col>` is as wide as the column made it — its cross size, which
/// the parent's cross pass already resolved. Nothing else is needed, which is why this pass can run
/// between the tracks and the placement and never before.
fn member_extent(
    dir: Direction,
    index: usize,
    cross: &[f32],
    tracks: Option<&Resolved>,
    grid: Option<&Grid>,
) -> Option<f32> {
    match (dir, tracks, grid) {
        (Direction::Horizontal, Some(tracks), Some(grid)) => {
            let place = grid.place(index);
            Some(tracks.span(place.main, place.main_span))
        }
        (Direction::Vertical, _, _) => cross
            .get(index)
            .copied()
            .filter(|extent| extent.is_finite()),
        _ => None,
    }
}

/// Whether the member states its own band extents, which is the one list a group cannot also write.
fn states_bands(arena: &TreeArena, child: NodeId, banded: Direction) -> bool {
    let layout = &arena.get(child).style.layout;
    match banded {
        Direction::Vertical => layout.rows.is_some(),
        Direction::Horizontal => layout.cols.is_some(),
    }
}

/// Hands one member its group's list, or asks its own content for one again.
fn write(arena: &mut TreeArena, child: NodeId, banded: Direction, bands: Bands) {
    let list = TrackList::new(bands.iter().map(|extent| Track::Fixed(*extent)).collect());
    let current = arena.get(child).style.sharing.clone();
    let next = match banded {
        Direction::Vertical => Sharing {
            shared_rows: Some(list),
            ..current
        },
        Direction::Horizontal => Sharing {
            shared_cols: Some(list),
            ..current
        },
    };
    replace(arena, child, next);
}

/// Clears whatever a previous pass had written, leaving the author's names alone.
fn clear(arena: &mut TreeArena, child: NodeId) {
    let current = arena.get(child).style.sharing.clone();
    if current.shared_rows.is_none() && current.shared_cols.is_none() {
        return;
    }
    let next = Sharing {
        shared_rows: None,
        shared_cols: None,
        ..current
    };
    replace(arena, child, next);
}

/// Writes a resolved list and marks the member for the next frame when it moved.
///
/// The mark is *recorded* as well as made, for the reason `publish_available` records its own: a mark
/// from inside layout dies with `discard_commit_marks`, and the list a parent publishes has to reach
/// the child's layout or the group would answer a frame late, forever.
fn replace(arena: &mut TreeArena, child: NodeId, next: Sharing) {
    if arena.get(child).style.sharing == next {
        return;
    }
    arena.get_mut(child).style.sharing = next;
    arena.offer_changed.push(child);
    arena.mark_dirty(child, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
}
