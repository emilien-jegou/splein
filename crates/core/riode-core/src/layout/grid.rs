// Responsibility: The occupancy of a tracked container — which cell each child takes and how many
// tracks it covers.

//! Tracks allocate; children occupy. This module is the occupancy: one plan per container per pass,
//! and the sequential path, the band pass and masonry all read the same plan instead of each
//! deriving a cell from a child's index.
//!
//! Everything here is in the flow's **own axes**: a `main` coordinate along the track list the
//! container stated, and a `cross` one that grows as the children need it. `span=(cols, rows)` and
//! `at=(col, row)` are physical, so the projection is a single decision made where the plan is
//! asked for ([`wants`]) — never a second meaning for a number the author stated.
//!
//! Three rules, and they are the whole of the placement contract:
//!
//! - **A pinned cell is reserved first.** Every child that states a coordinate takes its cell before
//!   any automatic placement runs, so an `at=` cell is never consumed by a box that came earlier in
//!   the traversal.
//! - **The main axis is bounded, the cross axis is not.** The stated track list is the main axis: a
//!   span wider than it, or a coordinate past its end, is refused rather than growing an implicit
//!   track. The cross axis grows freely, because a row that has to exist may exist.
//! - **A refusal falls back to the cursor, never to an overlap.** Two children at one cell is not a
//!   layout, so the later one is placed automatically and the caller is told: `absolute` is how a
//!   view says "these two boxes are on top of each other".

use smallvec::SmallVec;

use super::imports::*;

/// The cell one child takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    /// The track it starts on, along the stated list.
    pub(crate) main: usize,
    /// How many tracks of that list it covers.
    pub(crate) main_span: usize,
    /// The track it starts on across the flow.
    pub(crate) cross: usize,
    /// How many cross tracks it covers.
    pub(crate) cross_span: usize,
}

impl Default for Place {
    fn default() -> Self {
        Self::ONE
    }
}

impl Place {
    /// One cell at the origin — what a child that states nothing gets when nothing else is placed.
    pub(crate) const ONE: Self = Self {
        main: 0,
        main_span: 1,
        cross: 0,
        cross_span: 1,
    };

    /// Where the cell ends on the main axis, one past its last track.
    pub(crate) fn main_end(self) -> usize {
        self.main + self.main_span
    }

    /// Where the cell ends across the flow, one past its last track.
    pub(crate) fn cross_end(self) -> usize {
        self.cross + self.cross_span
    }
}

/// What one child asks for, in the flow's axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) main_span: usize,
    pub(crate) cross_span: usize,
    /// The track it pins on the stated list, or `None` for placement to choose.
    pub(crate) at_main: Option<usize>,
    /// The cross track it pins, or `None` for placement to choose.
    pub(crate) at_cross: Option<usize>,
}

impl Want {
    /// The same request held inside a grid `main` tracks wide, and the refusal if it had to be held.
    ///
    /// A span or a coordinate past the end of the stated list is the one refusal a reader can see
    /// without a tree: three columns cannot hold `span=(4, 1)` and have nothing at column four, so
    /// the request is trimmed to what exists and the caller is told.
    fn within(self, main: usize) -> (Self, Option<Refusal>) {
        let mut want = self;
        let mut refusal = None;
        if want.main_span > main {
            want.main_span = main;
            refusal = Some(Refusal::WiderThanTracks);
        }
        if want.at_main.is_some_and(|at| at + want.main_span > main) {
            want.at_main = None;
            refusal = Some(Refusal::WiderThanTracks);
        }
        (want, refusal)
    }

    /// Where the cursor has to be before this request can be honoured.
    ///
    /// A stated main coordinate behind the cursor cannot be reached without going back, so it opens
    /// the next line at that coordinate — which is CSS's rule for a partially positioned item, and
    /// the reason such an item does **not** reserve its cell ahead of the boxes before it: a
    /// coordinate is not a place in the reading order, a *cell* is.
    fn cursor_after(self, cursor: (usize, usize)) -> (usize, usize) {
        match self.at_main {
            Some(main) if main < cursor.1 => (cursor.0 + 1, main),
            Some(main) => (cursor.0, main),
            None => cursor,
        }
    }
}

/// Every child's request, projected onto the flow's axes.
pub(crate) fn wants(slots: &[Slot], dir: Direction) -> Vec<Want> {
    slots
        .iter()
        .map(|slot| {
            let (main_span, cross_span) = slot.span.along(dir);
            let (at_main, at_cross) = slot.at.along(dir);
            Want {
                main_span,
                cross_span,
                at_main,
                at_cross,
            }
        })
        .collect()
}

/// Why a child did not get the cell it asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Its span covers more tracks than the container stated.
    WiderThanTracks,
    /// The cell it named is already occupied by an earlier child.
    Taken,
    /// The cross track it pinned has no room for it on the main axis.
    NoRoom,
}

impl Refusal {
    /// The sentence a caller files, in the caller's own axis words.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::WiderThanTracks => "its span is wider than the container's tracks",
            Self::Taken => "the cell it states is already occupied",
            Self::NoRoom => "the line it states has no room on its axis",
        }
    }
}

/// The plan: one place per child, and the children of each cross track.
pub(crate) struct Grid {
    places: Vec<Place>,
    /// A CSR over the cross axis: `row(c)` is `items[starts[c]..starts[c + 1]]`.
    starts: SmallVec<[usize; 8]>,
    items: Vec<usize>,
    refused: SmallVec<[(usize, Refusal); 2]>,
    /// Children placed past the cross axis the container stated. Non-zero means *layout overflow*:
    /// the box wanted more tracks than its structure has, and the extra lines are painted outside
    /// it rather than being a fourth row the container pretends to own.
    overflowed: usize,
    /// Children whose position in the reading order is not their position in the tree — what `pack=`
    /// and `at=` can do. The number is the divergence, and `report_placement` is where it is said out
    /// loud, because the accessibility tree keeps declaration order and keyboard focus follows it.
    displaced: usize,
}

impl Grid {
    /// Buckets the places by cross track, which is the read the band pass does once per band.
    fn of(
        places: Vec<Place>,
        refused: SmallVec<[(usize, Refusal); 2]>,
        bound: Option<usize>,
    ) -> Self {
        let cross = places
            .iter()
            .map(|place| place.cross_end())
            .max()
            .unwrap_or(0);
        let mut starts: SmallVec<[usize; 8]> = SmallVec::from_elem(0, cross + 1);
        for place in &places {
            for track in place.cross..place.cross_end() {
                starts[track + 1] += 1;
            }
        }
        for index in 1..starts.len() {
            starts[index] += starts[index - 1];
        }
        let mut cursor = starts.clone();
        let mut items = vec![0usize; starts[cross]];
        for (item, place) in places.iter().enumerate() {
            for track in place.cross..place.cross_end() {
                items[cursor[track]] = item;
                cursor[track] += 1;
            }
        }
        // Layout overflow: a cell that starts at or past the stated cross tracks. Counted after the
        // plan rather than during it, because `pack=` and a reservation both move a child and the
        // question is only ever about where it ended up.
        let overflowed = bound.map_or(0, |bound| {
            places.iter().filter(|place| place.cross >= bound).count()
        });
        // The reading order against the tree order: both are index sequences, so the divergence is
        // how many children whose declaration index is not their position in `visual`.
        let mut visual: Vec<usize> = (0..places.len()).collect();
        visual.sort_by_key(|&item| (places[item].cross, places[item].main, item));
        let displaced = visual
            .iter()
            .enumerate()
            .filter(|(position, item)| *position != **item)
            .count();
        Self {
            places,
            starts,
            items,
            refused,
            overflowed,
            displaced,
        }
    }

    /// How many cross tracks the plan uses.
    pub(crate) fn cross(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// The cell child `item` takes.
    pub(crate) fn place(&self, item: usize) -> Place {
        self.places.get(item).copied().unwrap_or(Place::ONE)
    }

    /// The children whose cell touches cross track `cross`, in traversal order.
    pub(crate) fn row(&self, cross: usize) -> &[usize] {
        match (self.starts.get(cross), self.starts.get(cross + 1)) {
            (Some(start), Some(end)) => &self.items[*start..*end],
            _ => &[],
        }
    }

    /// Every child the plan could not honour, with the reason.
    pub(crate) fn refusals(&self) -> &[(usize, Refusal)] {
        &self.refused
    }

    /// How many children landed past the cross tracks the container stated.
    ///
    /// Non-zero is **layout overflow** — one of the four overflow facts, and the only one the layout
    /// pass owns (`layout/report.rs`). The box still paints, outside its own structure; `clip` crops
    /// it and `<scroll>` turns it into a viewport, and neither is this number's decision.
    pub(crate) fn overflowed(&self) -> usize {
        self.overflowed
    }

    /// How many children are not in the tree's order once the grid is read left-to-right.
    ///
    /// `pack="dense"` fills a hole a wide child left, `pack="masonry"` drops each child into the
    /// shortest lane, and `at=` reserves a cell out of order: all three move a box *visually* while
    /// the accessibility tree and the keyboard keep declaration order. A divergence is not a defect —
    /// it is what the author asked for — but it must be sayable, so the caller files it once.
    pub(crate) fn displaced(&self) -> usize {
        self.displaced
    }
}

/// The cells already taken, as a board of `main` tracks per cross row.
struct Board {
    main: usize,
    rows: usize,
    taken: Vec<bool>,
}

impl Board {
    fn new(main: usize) -> Self {
        Self {
            main,
            rows: 0,
            taken: Vec::new(),
        }
    }

    /// Whether `want` fits with its leading corner at `(cross, main)`.
    fn free(&mut self, cross: usize, main: usize, want: Want) -> bool {
        if main + want.main_span > self.main {
            return false;
        }
        self.grow(cross + want.cross_span);
        (cross..cross + want.cross_span).all(|row| {
            (main..main + want.main_span).all(|track| !self.taken[row * self.main + track])
        })
    }

    /// Claims the rectangle, which the caller has already checked with [`Board::free`].
    fn claim(&mut self, cross: usize, main: usize, want: Want) -> Place {
        self.grow(cross + want.cross_span);
        for row in cross..cross + want.cross_span {
            for track in main..main + want.main_span {
                self.taken[row * self.main + track] = true;
            }
        }
        Place {
            main,
            main_span: want.main_span,
            cross,
            cross_span: want.cross_span,
        }
    }

    /// Grows the board to at least `rows` cross tracks. Growth is an allocation, not a statement: a
    /// row nobody occupies costs a `false` per track and never reaches the plan.
    fn grow(&mut self, rows: usize) {
        if rows > self.rows {
            self.taken.resize(rows * self.main, false);
            self.rows = rows;
        }
    }

    /// Reserves a cell both of whose coordinates are stated.
    fn reserve(&mut self, cross: usize, main: usize, want: Want) -> Result<Place, Refusal> {
        if !self.free(cross, main, want) {
            return Err(Refusal::Taken);
        }
        Ok(self.claim(cross, main, want))
    }

    /// The first cell in cross track `cross` where `want` fits, or `None` when the line is full.
    ///
    /// A stated line is the only line this box may take: the main axis is bounded by the stated list,
    /// so a full line is a refusal rather than an overflow into the next one.
    fn within_line(&mut self, cross: usize, want: Want) -> Option<Place> {
        let mut main = 0;
        while main + want.main_span <= self.main {
            if self.free(cross, main, want) {
                return Some(self.claim(cross, main, want));
            }
            main += 1;
        }
        None
    }

    /// Places an automatic child at the first free cell at or after `from`.
    ///
    /// The scan slides along its line and only then starts the next, which is what makes reading
    /// order and placement order the same thing. `from` is the whole difference between sequential
    /// packing (continue where the last child ended) and `dense` (start over, so a hole left by a
    /// wide child is filled by the next narrow one).
    fn scan(&mut self, want: Want, from: (usize, usize)) -> Place {
        let (mut cross, mut main) = from;
        loop {
            if self.free(cross, main, want) {
                return self.claim(cross, main, want);
            }
            if main + 1 + want.main_span <= self.main {
                main += 1;
            } else {
                cross += 1;
                main = 0;
            }
        }
    }
}

/// Plans the occupancy of children in a container whose stated track list is `main` tracks wide.
///
/// `wants` is index-aligned with the children, and the answer is index-aligned too, so placement
/// reads a child's cell by the child's own index and never by counting how many landed before it.
///
/// `bound` is how many tracks the container stated *across* the flow (`rows=` on a `<row>`, `cols=`
/// on a `<col>`), or `None` when it stated none and the cross axis may grow as it likes. It does not
/// change where a child lands — an item past the end still gets a line, because a box with no line is
/// a box that vanished — it decides whether that line is *overflow*.
pub(crate) fn plan(main: usize, bound: Option<usize>, wants: &[Want], pack: Pack) -> Grid {
    let main = main.max(1);
    let mut board = Board::new(main);
    let mut places = vec![Place::ONE; wants.len()];
    let mut refused: SmallVec<[(usize, Refusal); 2]> = SmallVec::new();
    let mut pending: SmallVec<[(usize, Want); 8]> = SmallVec::new();
    // A cell both of whose coordinates are stated is a *place*, not a position in the reading order,
    // so it is reserved before anything else and cannot be taken by a box that came earlier.
    for (item, want) in wants.iter().copied().enumerate() {
        let (want, trimmed) = want.within(main);
        if let Some(refusal) = trimmed {
            refused.push((item, refusal));
        }
        match (want.at_main, want.at_cross) {
            (Some(main_at), Some(cross_at)) => match board.reserve(cross_at, main_at, want) {
                Ok(place) => places[item] = place,
                Err(refusal) => {
                    refused.push((item, refusal));
                    pending.push((item, want));
                }
            },
            _ => pending.push((item, want)),
        }
    }
    // Then everything else, in traversal order. A box that states one coordinate is placed *here*,
    // between its neighbours, because its coordinate says where it goes on one axis and the cursor
    // still says when — which is the difference between `at=` and a reservation.
    let dense = pack.is_dense();
    let mut cursor = (0, 0);
    for (item, want) in pending {
        let start = if dense {
            (0, 0)
        } else {
            want.cursor_after(cursor)
        };
        let mut refusal = None;
        // A stated line is the only line this box may take.
        let placed = match want.at_cross {
            Some(cross) => board.within_line(cross, want).or_else(|| {
                refusal = Some(Refusal::NoRoom);
                None
            }),
            None => None,
        };
        let place = placed.unwrap_or_else(|| board.scan(want, start));
        if let Some(refusal) = refusal {
            refused.push((item, refusal));
        }
        places[item] = place;
        cursor = (place.cross, place.main_end());
    }
    Grid::of(places, refused, bound)
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
