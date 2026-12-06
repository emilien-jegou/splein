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
    /// Equal gaps between children, half-gaps at the ends (CSS `space-around`).
    Around,
    /// Equal gaps between children and at the ends (CSS `space-evenly`).
    Evenly,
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
        let base = match self.gap {
            Gap::Fixed(v) => Gap::Split {
                vertical: v,
                horizontal: v,
            },
            split => split,
        };
        match (self.gap_x, self.gap_y) {
            // Nothing declarative to override: the `gap` pair stands as written.
            (None, None) => base,
            // A physical axis stated on its own wins over the pair it is part of — the same rank
            // rule `px=` has over `p=`. Direction is not consulted: `gap_x` is horizontal in every
            // container, which is the whole reason it exists.
            (x, y) => Gap::Split {
                horizontal: x.unwrap_or_else(|| base.horizontal_px()),
                vertical: y.unwrap_or_else(|| base.vertical_px()),
            },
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

/// The `items=` vocabulary: the four alignments, each with the axis word that
/// names it.
///
/// One list, and the widest one: `items="middle"`, `"top"` and `"before"` are the
/// same words `<col items="middle">` accepts, because a grammar with two
/// vocabularies is a grammar with no contract — the `view!` attribute is checked
/// while compiling and this function is what a Rust caller reaches, and the two
/// must accept the same words.
fn parse_alignment(s: &str) -> Option<Alignment> {
    match s.trim().to_lowercase().as_str() {
        "start" | "left" | "top" | "before" => Some(Alignment::Start),
        "center" | "middle" => Some(Alignment::Center),
        "end" | "right" | "bottom" | "after" => Some(Alignment::End),
        "stretch" => Some(Alignment::Stretch),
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

/// The `place=` vocabulary: the cross-axis value first, the main-axis value
/// second — `<cross>` or `<cross> <main>` (CSS `place-content` order).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Place {
    pub items: Alignment,
    pub justify: Distribution,
}

impl Place {
    /// One value: both axes share it. A cross-only word (`stretch`) carries
    /// no main-axis meaning and falls back to `Start` there.
    pub fn single(value: &str) -> Option<Self> {
        let items = parse_alignment(value)?;
        let justify = parse_justify(value).unwrap_or(Distribution::Start);
        Some(Self { items, justify })
    }

    /// Two values, `<cross> <main>` as in CSS `place-content`.
    pub fn pair(value: &str) -> Option<Self> {
        let (cross, main) = value.split_once(' ')?;
        Some(Self {
            items: parse_alignment(cross)?,
            justify: parse_justify(main)?,
        })
    }
}

impl From<&str> for Place {
    /// One token sets both axes, two tokens are `<cross> <main>`. An
    /// axis-mismatched word degenerates to `Start` on its axis, mirroring
    /// the resolution rule documented on `PhysAlign`.
    fn from(value: &str) -> Self {
        Self::single(value)
            .or_else(|| Self::pair(value))
            .unwrap_or_default()
    }
}

/// The `justify=` / `content=` vocabulary.
///
/// This is the one distribution parser — `Distribution::from_str` is wired to it
/// directly, so a word `view!` accepts cannot be one a Rust caller is refused.
fn parse_justify(s: &str) -> Option<Distribution> {
    match s.trim().to_lowercase().as_str() {
        "start" | "left" | "top" | "before" => Some(Distribution::Start),
        "center" | "middle" => Some(Distribution::Center),
        "end" | "right" | "bottom" | "after" => Some(Distribution::End),
        "between" | "space-between" | "spacebetween" => Some(Distribution::SpaceBetween),
        "around" | "space-around" => Some(Distribution::Around),
        "evenly" | "space-evenly" => Some(Distribution::Evenly),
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
    parse_justify,
    Distribution::Start,
    "bad distribution"
);
crate::parse_string_enum!(FlowWrap, parse_flow_wrap, FlowWrap::NoWrap, "bad flow_wrap");
