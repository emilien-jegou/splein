// Main-axis direction, distribution, and cross-axis alignment models.

use crate::foundation::spacing::Gap;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Distribution {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Main-axis wrapping policy for flex containers.
///
/// `NoWrap` (default) preserves the historical single-line behavior: overflow
/// shrinks (down to min-content floors) or overflows. `Wrap` buckets children
/// into lines against the available main-axis space; lines stack along the
/// cross axis separated by the cross gap, and cross-axis `Alignment` applies
/// *within* each line band (whose height is the tallest child in that line).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum FlowWrap {
    #[default]
    NoWrap,
    Wrap,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LayoutConfig {
    pub direction: Direction,
    pub gap: Gap,
    pub alignment: Alignment,
    pub distribution: Distribution,
    pub flow_wrap: FlowWrap,
    /// Physical horizontal spacing (`gap_x`), overriding the main/cross split
    /// on the x axis in every direction (T5.5). `None` — nothing declared it.
    pub gap_x: Option<f32>,
    /// Physical vertical spacing (`gap_y`), same rule on the y axis.
    pub gap_y: Option<f32>,
    /// Column mode on a horizontal flow: children bucket into bands of
    /// exactly `n` cells (T4.3). `None` — the flow wraps by content.
    pub cols: Option<GridCols>,
    /// How the wrapped line bands themselves distribute along the cross
    /// axis when the container is taller than its bands — CSS `align-content`
    /// (T3.6). `None` — bands stack from the cross start.
    pub content: Option<Distribution>,
}

/// The `cols=` vocabulary: a fixed count or an auto count with a per-cell
/// minimum, recomputed every layout pass (T4.3).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GridCols {
    /// Exactly `n` columns; a band's cells share its width.
    Count(u32),
    /// As many columns of at least `min` px as fit; the leftover space
    /// stretches the band's cells equally.
    Fit { min: f32 },
    /// As many columns of at least `min` px as fit; cells keep `min` and
    /// the row keeps its leftover.
    Fill { min: f32 },
}

impl From<u32> for GridCols {
    fn from(n: u32) -> Self {
        Self::Count(n)
    }
}

impl From<&str> for GridCols {
    /// `"3"`, `"repeat(auto-fit, 180)"`, or `"repeat(auto-fill, 120)"` —
    /// the same grammar CSS's `grid-template-columns` repeats use, minus
    /// the tracks (T4.3 refuses spans and named tracks deliberately).
    fn from(s: &str) -> Self {
        let s = s.trim();
        if let Some(rest) = s.strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')) {
            let (mode, min) = rest
                .split_once(',')
                .unwrap_or_else(|| panic!("invalid cols `{s}`; use `repeat(auto-fit, min)`"));
            let min: f32 = min
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("invalid cols `{s}`; the minimum must be a number"));
            match mode.trim() {
                "auto-fit" => Self::Fit { min },
                "auto-fill" => Self::Fill { min },
                other => panic!("invalid cols `{s}`; use auto-fit or auto-fill, not `{other}`"),
            }
        } else {
            let n: u32 = s
                .parse()
                .unwrap_or_else(|_| panic!("invalid cols `{s}`; use a count or `repeat(auto-fit, min)`"));
            Self::Count(n)
        }
    }
}

impl GridCols {
    /// The column count this mode resolves to right now, from the content
    /// width and the main gap. Recomputed every layout pass — the count is
    /// an input to sizing, never a constant (T4.3).
    pub fn column_count(self, avail: f32, gap: f32) -> usize {
        match self {
            Self::Count(n) => (n as usize).max(1),
            Self::Fit { min } | Self::Fill { min } => {
                if !avail.is_finite() {
                    return 1;
                }
                let min = if min.is_finite() { min.max(1.0) } else { 1.0 };
                (((avail.max(0.0) + gap) / (min + gap)).floor() as usize).max(1)
            }
        }
    }
}

impl LayoutConfig {
    /// The narrowest constructor: no distribution, no wrapping.
    pub const fn new(direction: Direction, gap: Gap, alignment: Alignment) -> Self {
        Self::with_distribution(direction, gap, alignment, Distribution::Start)
    }

    /// Adds an explicit main-axis distribution; wrapping stays off.
    pub const fn with_distribution(
        direction: Direction,
        gap: Gap,
        alignment: Alignment,
        distribution: Distribution,
    ) -> Self {
        Self::with_wrap(direction, gap, alignment, distribution, FlowWrap::NoWrap)
    }

    /// The one initializer: every field is written here, so a new field cannot leave the
    /// narrower constructors stale.
    pub const fn with_wrap(
        direction: Direction,
        gap: Gap,
        alignment: Alignment,
        distribution: Distribution,
        flow_wrap: FlowWrap,
    ) -> Self {
        Self {
            direction,
            gap,
            alignment,
            distribution,
            flow_wrap,
            gap_x: None,
            gap_y: None,
            cols: None,
            content: None,
        }
    }

    /// The flow-relative gap with the physical axes folded in: `gap_x` is the
    /// horizontal spacing and `gap_y` the vertical one, in every direction —
    /// a `col`'s `gap_x=16` spaces its children horizontally, never vertically
    /// (T5.5). An undeclared physical axis falls back to the `gap` value.
    pub fn effective_gap(&self) -> Gap {
        let (horizontal, vertical) = match (self.gap_x, self.gap_y) {
            (None, None) => return self.gap,
            (x, y) => match self.direction {
                Direction::Horizontal => (x, y),
                Direction::Vertical => (y, x),
            },
        };
        let base = match self.gap {
            Gap::Fixed(v) => Gap::Split { main: v, cross: v },
            split => split,
        };
        Gap::Split {
            main: horizontal.unwrap_or_else(|| base.main_px()),
            cross: vertical.unwrap_or_else(|| base.cross_px()),
        }
    }
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self::new(Direction::Horizontal, Gap::Fixed(0.0), Alignment::Start)
    }
}

fn parse_direction(s: &str) -> Option<Direction> {
    match s.trim().to_lowercase().as_str() {
        "horizontal" | "row" | "x" => Some(Direction::Horizontal),
        "vertical" | "column" | "col" | "y" => Some(Direction::Vertical),
        _ => None,
    }
}

fn parse_alignment(s: &str) -> Option<Alignment> {
    match s.trim().to_lowercase().as_str() {
        "start" => Some(Alignment::Start),
        "center" => Some(Alignment::Center),
        "end" => Some(Alignment::End),
        "stretch" => Some(Alignment::Stretch),
        _ => None,
    }
}

fn parse_distribution(s: &str) -> Option<Distribution> {
    match s.trim().to_lowercase().as_str() {
        "start" => Some(Distribution::Start),
        "center" => Some(Distribution::Center),
        "end" => Some(Distribution::End),
        "space-between" | "spacebetween" => Some(Distribution::SpaceBetween),
        _ => None,
    }
}

fn parse_flow_wrap(s: &str) -> Option<FlowWrap> {
    match s.trim().to_lowercase().as_str() {
        "wrap" => Some(FlowWrap::Wrap),
        "nowrap" | "no" | "none" => Some(FlowWrap::NoWrap),
        _ => None,
    }
}

/// Physical-axis alignment intent: always means the same edge regardless of
/// row/col direction (unlike `Alignment`/`Distribution`, which are main/cross).
///
/// `Between` and `Stretch` are axis-specific: `Between` only exists along a
/// main axis, `Stretch` only along a cross axis; a mismatched request falls
/// back to `Start` at resolution (see `GroupElement::resolved_layout`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum PhysAlign {
    #[default]
    Start,
    Center,
    End,
    /// Distribute children with equal gaps, flush at both ends (main axis).
    Between,
    /// Grow children to fill the axis (cross axis).
    Stretch,
}

impl PhysAlign {
    /// Main-axis reading: what this intent means as a `Distribution`.
    pub fn as_distribution(self) -> Distribution {
        match self {
            PhysAlign::Start => Distribution::Start,
            PhysAlign::Center => Distribution::Center,
            PhysAlign::End => Distribution::End,
            PhysAlign::Between => Distribution::SpaceBetween,
            // Stretch is a cross-axis concept; on the main axis it degenerates.
            PhysAlign::Stretch => Distribution::Start,
        }
    }

    /// Cross-axis reading: what this intent means as an `Alignment`.
    pub fn as_alignment(self) -> Alignment {
        match self {
            PhysAlign::Start => Alignment::Start,
            PhysAlign::Center => Alignment::Center,
            PhysAlign::End => Alignment::End,
            // Space-between has no cross-axis meaning; center-ish fallback.
            PhysAlign::Between => Alignment::Start,
            PhysAlign::Stretch => Alignment::Stretch,
        }
    }
}

fn parse_phys_align(s: &str) -> Option<PhysAlign> {
    match s.trim().to_lowercase().as_str() {
        "start" | "left" | "top" | "before" => Some(PhysAlign::Start),
        "center" | "middle" => Some(PhysAlign::Center),
        "end" | "right" | "bottom" | "after" => Some(PhysAlign::End),
        "between" | "space-between" | "spacebetween" => Some(PhysAlign::Between),
        "stretch" => Some(PhysAlign::Stretch),
        _ => None,
    }
}

// One parser per enum, one conversion policy for all five: `FromStr` reports the rejected
// spelling, `From<&str>` falls back to that enum's own default. The aliases live in the
// parsers above.
crate::parse_string_enum!(Direction, parse_direction, Direction::Horizontal, "bad direction");
crate::parse_string_enum!(Alignment, parse_alignment, Alignment::Start, "bad alignment");
crate::parse_string_enum!(
    Distribution,
    parse_distribution,
    Distribution::Start,
    "bad distribution"
);
crate::parse_string_enum!(FlowWrap, parse_flow_wrap, FlowWrap::NoWrap, "bad flow_wrap");
crate::parse_string_enum!(PhysAlign, parse_phys_align, PhysAlign::Start, "bad physical alignment");
