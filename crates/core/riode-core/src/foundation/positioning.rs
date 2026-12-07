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
    pub fn offset_in(self, parent_w: f32, parent_h: f32, child_w: f32, child_h: f32) -> (f32, f32) {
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

impl Anchors {
    pub fn derive_size(&self, parent_width: f32, parent_height: f32) -> (Option<f32>, Option<f32>) {
        let width = match (self.left, self.right) {
            (Some(l), Some(r)) => Some((parent_width - l - r).max(0.0)),
            _ => None,
        };
        let height = match (self.top, self.bottom) {
            (Some(t), Some(b)) => Some((parent_height - t - b).max(0.0)),
            _ => None,
        };
        (width, height)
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
