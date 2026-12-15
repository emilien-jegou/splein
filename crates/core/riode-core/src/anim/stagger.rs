// Responsibility: The stagger value — how many entries a run has, how far apart they sit, and which one starts first.

/// Which item of a run starts first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaggerFrom {
    /// The first item starts immediately; the run travels forwards.
    First,
    /// The last item starts immediately; the run travels backwards.
    Last,
    /// The middle item starts first; the run travels outwards.
    Center,
}

/// A run of entries spaced `delay` seconds apart, either one row long or laid
/// out as a grid.
///
/// This is the timeline form of the motion spec's stagger (§1.6): the spacing
/// is one value the builder reads per index, not index arithmetic repeated at
/// every call site. A [`Stagger::new`] run is 1-D; a [`Stagger::grid`] run is
/// `rows × cols` and measures each cell's distance from the chosen corner or
/// centre, which is what makes a wall of cells ripple outwards instead of
/// sweeping left to right.
///
/// ```ignore
/// timeline()
///     .stagger()
///     .stagger(Stagger::new(rows.len(), 0.05).starting_from(StaggerFrom::Last))
///     .from(0.0)
///     .to(1.0)
///     .transition(Transition::ease(0.2).out_cubic())
///     .write(move |index, opacity| rows[index].set_opacity(opacity))
///     .call();
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stagger {
    count: usize,
    delay: f32,
    from: StaggerFrom,
    shape: Shape,
}

/// How the indices of a run map onto space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// One row: index *is* the position.
    Run,
    /// `rows × cols`, filled left to right then top to bottom.
    Grid { cols: usize },
}

#[bon::bon]
impl Stagger {
    /// A run of `count` entries, each starting `delay` seconds after the one
    /// before it, beginning with the first.
    pub fn new(count: usize, delay: f32) -> Self {
        Self {
            count,
            delay: if delay.is_finite() {
                delay.max(0.0)
            } else {
                0.0
            },
            from: StaggerFrom::First,
            shape: Shape::Run,
        }
    }

    /// A `rows × cols` grid, filled left to right then top to bottom.
    ///
    /// The item at `index` starts `delay` seconds after every item one *ring*
    /// away from the chosen corner or centre, where a ring is the larger of the
    /// row and column distances (the Chebyshev metric). The larger axis is the
    /// right one here: a square ring is what reads as a ripple, and a Euclidean
    /// distance would put the diagonal corners on a different beat than their
    /// neighbours, which reads as a smear.
    ///
    /// A zero `rows` or `cols` counts as one, so `grid(0, 4, …)` is a single
    /// row of four and `grid(3, 0, …)` a single column of three.
    #[builder]
    pub fn grid(rows: usize, cols: usize, delay: f32, from: StaggerFrom) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            count: rows.saturating_mul(cols),
            delay: if delay.is_finite() {
                delay.max(0.0)
            } else {
                0.0
            },
            from,
            shape: Shape::Grid { cols },
        }
    }

    /// Counts the run from another item — `.starting_from(StaggerFrom::Last)`.
    pub fn starting_from(mut self, from: StaggerFrom) -> Self {
        self.from = from;
        self
    }

    /// How many entries the run has.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The delay, in seconds, applied to the entry at `index`.
    pub fn offset(&self, index: usize) -> f32 {
        let rank = match self.shape {
            Shape::Run => self.run_rank(index),
            Shape::Grid { cols } => self.grid_ring(index, cols),
        };
        rank * self.delay
    }

    /// Distance from the chosen end of a one-row run, in items.
    fn run_rank(&self, index: usize) -> f32 {
        let last = self.count.saturating_sub(1) as f32;
        match self.from {
            StaggerFrom::First => index as f32,
            StaggerFrom::Last => last - index as f32,
            StaggerFrom::Center => index.abs_diff(self.count.saturating_sub(1) / 2) as f32,
        }
    }

    /// Distance from the anchor cell, in rings — the larger axis, so a square
    /// ring shares one beat.
    fn grid_ring(&self, index: usize, cols: usize) -> f32 {
        let rows = self.count.saturating_div(cols).max(1);
        let (row, col) = (index / cols, index % cols);
        let (anchor_row, anchor_col) = match self.from {
            StaggerFrom::First => (0, 0),
            StaggerFrom::Last => (rows.saturating_sub(1), cols.saturating_sub(1)),
            StaggerFrom::Center => (rows.saturating_sub(1) / 2, cols.saturating_sub(1) / 2),
        };
        let d_row = row.abs_diff(anchor_row);
        let d_col = col.abs_diff(anchor_col);
        d_row.max(d_col) as f32
    }
}
