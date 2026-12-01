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

/// A run of `count` entries spaced `delay` seconds apart.
///
/// This is the timeline form of the motion spec's stagger (§1.6): the spacing
/// is one value the builder reads per index, not index arithmetic repeated at
/// every call site. The grid form (per-cell distance from a centre in two
/// dimensions) is a separate item and deliberately absent — a run is 1-D.
///
/// ```ignore
/// timeline().stagger(
///     Stagger::new(rows.len(), 0.05).starting_from(StaggerFrom::Last),
///     0.0, 1.0,
///     Transition::ease(0.2, Ease::OutCubic),
///     move |index, opacity| rows[index].set_opacity(opacity),
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stagger {
    count: usize,
    delay: f32,
    from: StaggerFrom,
}

impl Stagger {
    /// A run of `count` entries, each starting `delay` seconds after the one
    /// before it, beginning with the first.
    pub fn new(count: usize, delay: f32) -> Self {
        Self {
            count,
            delay: if delay.is_finite() { delay.max(0.0) } else { 0.0 },
            from: StaggerFrom::First,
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
        let last = self.count.saturating_sub(1) as f32;
        let rank = match self.from {
            StaggerFrom::First => index as f32,
            StaggerFrom::Last => last - index as f32,
            StaggerFrom::Center => index.abs_diff(self.count.saturating_sub(1) / 2) as f32,
        };
        rank * self.delay
    }
}
