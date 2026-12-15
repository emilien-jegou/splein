// Absolute anchoring and edge constraint derivation.

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Anchors {
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
    /// Where the box's own middle sits, horizontally — `center-x`.
    pub center_x: Option<f32>,
    /// Where the box's own middle sits, vertically — `center-y`.
    pub center_y: Option<f32>,
}

impl Anchor {
    /// Client-side offset of a `child_w × child_h` box inside a
    /// `parent_w × parent_h` box under this anchor, in content-space pixels.
    ///
    /// The engine's out-of-flow machinery (exclusion from flex/min-size,
    /// padding-box resolution in `allocate_absolute`) stays in the solver —
    /// that is mechanism. But a preset like "center" is pure arithmetic over
    /// already-known sizes, so user code can position with `absolute()` plus
    /// this helper and never touch the `Anchor` wire format. That is the
    /// client-side path for anchor presets.
    pub fn offset_in(self, parent: [f32; 2], child: [f32; 2]) -> (f32, f32) {
        let [parent_w, parent_h] = parent;
        let [child_w, child_h] = child;
        let x = match self {
            Anchor::TopLeft | Anchor::Left | Anchor::BottomLeft => 0.0,
            Anchor::Top | Anchor::Center | Anchor::Bottom => ((parent_w - child_w) * 0.5).max(0.0),
            Anchor::TopRight | Anchor::Right | Anchor::BottomRight => (parent_w - child_w).max(0.0),
        };
        let y = match self {
            Anchor::TopLeft | Anchor::Top | Anchor::TopRight => 0.0,
            Anchor::Left | Anchor::Center | Anchor::Right => ((parent_h - child_h) * 0.5).max(0.0),
            Anchor::BottomLeft | Anchor::Bottom | Anchor::BottomRight => {
                (parent_h - child_h).max(0.0)
            }
        };
        (x, y)
    }
}

impl Anchor {
    /// The edge each axis of this anchor positions: across first, then down.
    ///
    /// The nine words are four rows and three columns of one grid, and this is that grid written
    /// once. `TopLeft` is `Start` across and `Start` down; `Center` is `Center` twice; the rest
    /// follow. Every other reading of the enum (placement, the clamp, the client-side helper below)
    /// starts from these two answers, so a word cannot mean one thing while placing and another while
    /// measuring.
    pub(crate) fn edges(self) -> (Edge, Edge) {
        match self {
            Anchor::TopLeft => (Edge::Start, Edge::Start),
            Anchor::Top => (Edge::Center, Edge::Start),
            Anchor::TopRight => (Edge::End, Edge::Start),
            Anchor::Left => (Edge::Start, Edge::Center),
            Anchor::Center => (Edge::Center, Edge::Center),
            Anchor::Right => (Edge::End, Edge::Center),
            Anchor::BottomLeft => (Edge::Start, Edge::End),
            Anchor::Bottom => (Edge::Center, Edge::End),
            Anchor::BottomRight => (Edge::End, Edge::End),
        }
    }
}

crate::parse_string_enum!(Anchor, parse_anchor, Anchor::TopLeft, "bad anchor");

fn parse_anchor(s: &str) -> Option<Anchor> {
    match s.trim().to_lowercase().replace(['-', '_'], "-").as_str() {
        "top-left" | "topleft" => Some(Anchor::TopLeft),
        "top" => Some(Anchor::Top),
        "top-right" | "topright" => Some(Anchor::TopRight),
        "left" => Some(Anchor::Left),
        "center" | "middle" => Some(Anchor::Center),
        "right" => Some(Anchor::Right),
        "bottom-left" | "bottomleft" => Some(Anchor::BottomLeft),
        "bottom" => Some(Anchor::Bottom),
        "bottom-right" | "bottomright" => Some(Anchor::BottomRight),
        _ => None,
    }
}

/// The dimensions and margins used to resolve one anchored axis.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct AxisMetrics {
    parent: f32,
    desired: f32,
    margins: (f32, f32),
}

impl AxisMetrics {
    /// States the parent extent, desired child extent, and leading/trailing margins.
    pub const fn new(parent: f32, desired: f32, margins: (f32, f32)) -> Self {
        Self {
            parent,
            desired,
            margins,
        }
    }
}

impl Anchors {
    /// The horizontal answer: where the box starts and how wide it is, both parent-local.
    ///
    /// The numbers come from the box's own stated coordinates, and the anchor answers the axis they
    /// leave empty — which is what makes `anchor` a *default* alignment per axis and an inset a
    /// specific coordinate that wins on its axis. Specific beats default, the same way `self-align`
    /// beats `items`.
    ///
    /// `parent` and the margins are here for the anchor's own fallback alone: a stated coordinate is
    /// taken as written, because a coordinate is a statement and not a preference.
    pub fn across(self, anchor: Anchor, metrics: AxisMetrics) -> (f32, f32) {
        resolve_axis(
            AxisStated {
                start: self.left,
                end: self.right,
                center: self.center_x,
            },
            anchor.edges().0,
            metrics.parent,
            metrics.desired,
            metrics.margins,
        )
    }

    /// The vertical twin of [`Anchors::across`].
    pub fn down(self, anchor: Anchor, metrics: AxisMetrics) -> (f32, f32) {
        resolve_axis(
            AxisStated {
                start: self.top,
                end: self.bottom,
                center: self.center_y,
            },
            anchor.edges().1,
            metrics.parent,
            metrics.desired,
            metrics.margins,
        )
    }
}

/// What one axis states: an edge, the far edge, the middle, or some of them.
#[derive(Copy, Clone, Debug, Default)]
struct AxisStated {
    start: Option<f32>,
    end: Option<f32>,
    center: Option<f32>,
}

impl AxisStated {
    /// Whether any coordinate is stated, in which case the anchor has nothing to add.
    fn any(&self) -> bool {
        self.start.is_some() || self.end.is_some() || self.center.is_some()
    }
}

/// Which of a box's own edges an anchor positions on one axis.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    /// The leading edge: `left`, `top`.
    Start,
    /// The box's own middle: `center-x`, `center-y`.
    Center,
    /// The trailing edge: `right`, `bottom`.
    End,
}

impl Edge {
    /// The one coordinate this edge means on a `parent`-long axis, for a box `desired` long.
    ///
    /// The overflow clamp rides in the coordinate rather than in a branch at the call site: a box
    /// that cannot fit inside its parent with its margins keeps its *leading* edge on the start
    /// margin instead of starting before it. One rule for all three edges, and the answer that keeps
    /// something on screen — "a centred box half off both sides" is worse than a start-aligned one.
    fn coordinate(self, parent: f32, desired: f32, (start, end): (f32, f32)) -> AxisStated {
        match self {
            Edge::Start => AxisStated {
                start: Some(start),
                ..AxisStated::default()
            },
            Edge::Center => AxisStated {
                center: Some(if desired >= parent {
                    start + desired * 0.5
                } else {
                    (parent - desired) * 0.5 + (start - end) * 0.5 + desired * 0.5
                }),
                ..AxisStated::default()
            },
            Edge::End => AxisStated {
                end: Some((parent - desired - end).max(start) + desired),
                ..AxisStated::default()
            },
        }
    }
}

/// Resolves one axis of a positioned box: the stated coordinates, or the anchor's edge when the axis
/// states none.
///
/// The ladder, in the order it is applied: two edges derive the extent; an edge and the middle
/// derive it too, because a middle is half the distance from an edge to the far one; a single
/// coordinate keeps the box's own desired extent. Three states on one axis are over-determined, and
/// the two edges win — the compile-time check refuses the spelling, and a coordinate that arrived as
/// a value is resolved rather than dropped.
///
/// One ladder for both spellings is the point: `anchor="bottom-right"` and `right={40}` are the same
/// question asked with a default and with a number, so they resolve through the same arithmetic.
fn resolve_axis(
    stated: AxisStated,
    edge: Edge,
    parent: f32,
    desired: f32,
    margins: (f32, f32),
) -> (f32, f32) {
    let stated = if stated.any() {
        stated
    } else {
        edge.coordinate(parent, desired, margins)
    };
    match (stated.start, stated.end, stated.center) {
        (Some(start), Some(end), _) => (start, (end - start).max(0.0)),
        (Some(start), None, Some(center)) => (start, ((center - start) * 2.0).max(0.0)),
        (None, Some(end), Some(center)) => {
            let size = ((end - center) * 2.0).max(0.0);
            (end - size, size)
        }
        (Some(start), None, None) => (start, desired),
        (None, Some(end), None) => (end - desired, desired),
        (None, None, Some(center)) => (center - desired * 0.5, desired),
        // The anchor fills an empty axis, so this arm is only reachable for an `Anchors` that was
        // built by hand with no edge to answer for it — a start-aligned box is the safe answer.
        (None, None, None) => (margins.0, desired),
    }
}

/// What a box is measured against: `flow` (the default) is sized and placed by
/// its parent's layout, `absolute` is placed by its `anchor` and excluded from
/// the flow. The prop-boundary word for the placement question (T5.4); `fixed`
/// and `sticky` land with their containing-block work (T3.2 / T6), and the
/// `reserve` placement keyword with T3.5.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Position {
    /// Sized and placed by the parent's layout, in the flow.
    #[default]
    Flow,
    /// Placed by its anchor against the parent, excluded from the flow.
    Absolute,
    /// Like `Absolute`, but anchored against the WINDOW surface rather than
    /// the parent — and therefore outside its ancestors' clips, exactly as it
    /// is outside their layout: see [`Position::is_fixed`].
    Fixed,
}

impl Position {
    /// Whether the box sits outside its parent's flow.
    #[inline(always)]
    pub fn is_absolute(self) -> bool {
        matches!(self, Self::Absolute | Self::Fixed)
    }

    /// Whether the box is placed against the window surface rather than against its parent.
    ///
    /// The one fact paint has to agree with: a box anchored to the window is not inside the page
    /// that scrolls under it, so its ancestors' clips do not describe anything it paints.
    #[inline(always)]
    pub fn is_fixed(self) -> bool {
        matches!(self, Self::Fixed)
    }
}

#[cfg(test)]
#[path = "positioning_tests.rs"]
mod positioning_tests;
