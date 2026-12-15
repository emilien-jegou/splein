// Responsibility: The window's vocabulary — spans, coordinates, edges, growth quanta — and the one
// per-axis extent rule that turns a track table into the size a content box states.

use super::super::tracks::ScrollTrack;
use super::range::ratchet;
use std::ops::{Range, RangeFrom, RangeFull};

/// One axis of logical indices: where it begins, and where it stops (or `None` for open).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// First index that exists.
    pub start: usize,
    /// One past the last index; `None` means the axis never ends.
    pub end: Option<usize>,
}

impl Span {
    /// An axis with no end: `{..}`.
    pub const fn open() -> Self {
        Self {
            start: 0,
            end: None,
        }
    }

    /// `len` indices counted from zero: `{0..len}`.
    pub const fn bounded(len: usize) -> Self {
        Self {
            start: 0,
            end: Some(len),
        }
    }

    /// Whether this axis can be outrun.
    pub fn is_open(self) -> bool {
        self.end.is_none()
    }
}

impl From<RangeFull> for Span {
    fn from(_: RangeFull) -> Self {
        Self::open()
    }
}

impl From<Range<usize>> for Span {
    fn from(range: Range<usize>) -> Self {
        Self {
            start: range.start,
            end: Some(range.end),
        }
    }
}

impl From<RangeFrom<usize>> for Span {
    fn from(range: RangeFrom<usize>) -> Self {
        Self {
            start: range.start,
            end: None,
        }
    }
}

impl From<usize> for Span {
    fn from(len: usize) -> Self {
        Self::bounded(len)
    }
}

/// One absolute cell index. Not a window offset, not an ordinal.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Coord {
    /// The row index.
    pub row: usize,
    /// The column index.
    pub col: usize,
}

/// A rectangle of indices, half-open on both axes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoordRange {
    /// The rows this range covers.
    pub rows: Range<usize>,
    /// The columns this range covers.
    pub cols: Range<usize>,
}

/// Which edge of a span a window reached.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The floor of the row axis.
    Top,
    /// The end of the row axis.
    Bottom,
    /// The floor of the column axis.
    Left,
    /// The end of the column axis.
    Right,
}

/// What a window reports when it comes within the lead band of an edge of its content.
#[derive(Clone, Debug)]
pub struct Reach {
    /// The edge that was reached.
    pub edge: Edge,
    /// The window that tripped it, overscan included, absolute indices.
    pub cells: CoordRange,
}

/// How far an open axis extends each time the window approaches its end.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Grow {
    /// One viewport at a time — the canvas feel.
    Page,
    /// One whole track at a time — a feed that must not show more than it has.
    Cell,
    /// A fixed number of pixels.
    Px(f32),
    /// Never: an open axis then stops two viewports in.
    None,
}

/// One axis' share of the extent computation.
pub(super) struct AxisExtent<'a> {
    pub(super) track: &'a ScrollTrack,
    pub(super) span: Span,
    pub(super) offset: f64,
    pub(super) viewport: f64,
    pub(super) grow: Grow,
    pub(super) lead: f32,
    pub(super) claimed: f64,
}

/// The extent one axis must report: exact when bounded, ratcheted when open.
pub(super) fn axis_extent(args: AxisExtent<'_>) -> f64 {
    if let Some(end) = args.span.end {
        return args.track.total(end);
    }
    let quantum = match args.grow {
        Grow::Page => args.viewport,
        Grow::Cell => args
            .track
            .size(args.track.index_at(args.offset + args.viewport)) as f64,
        Grow::Px(px) => px as f64,
        Grow::None => return args.claimed.max(args.viewport.max(1.0) * 2.0),
    };
    let need = args.offset + args.viewport * (1.0 + args.lead.max(0.0) as f64);
    ratchet(args.claimed, need, args.viewport, quantum)
}

/// An extent as the `f32` a computed property publishes.
///
/// An extent arrives as `f64` from the track and is drawn as `f32`: the narrowing is the grammar's
/// own precision, stated once instead of at each of the places an extent is read.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the layout grammar's extents are `f32` and this is the one door into it"
)]
pub(super) fn as_px(value: f64) -> f32 {
    value as f32
}

/// One axis' content offset as the window reads it: where the viewport is looking, measured from
/// where that axis' index 0 sits.
///
/// The area publishes content pixels; a track table's index 0 is not necessarily at content 0 (a
/// canvas with negative coordinates puts dead space above and left of it). Every place the window
/// turns an offset into an index goes through here, so the translation is stated once.
pub(super) fn local_at(at: f32, origin: f32) -> f64 {
    f64::from(at - origin)
}

/// Whether a viewport measured less content than the window claims for it — the sized-wrapper
/// mistake, said out loud.
///
/// The up channel is measurement: the content box states the extent [`axis_extent`] computed, the
/// viewport measures that box, and `max` falls out of the difference. A sized `<g>` between the two
/// becomes the measured box, so the statement never arrives: `max` comes out short, the tail of a
/// virtual list is unreachable, and nothing anywhere says so.
///
/// `max + viewport` is the height the viewport *did* measure, so a claim above it is a claim that
/// did not arrive. Only asked when `max > 0`, because that is the only case where the measured
/// height is recoverable from it — a wrapper shorter than its viewport fits, and an unfitted wrapper
/// is visible on screen rather than silent.
pub(super) fn wire_eaten(stated: f64, measured_max: f32, viewport: f32) -> bool {
    // Sub-pixel slack: rounding at the edges of a long track is not a wrapper.
    const SLACK: f64 = 1.0;
    measured_max > 0.0 && stated > f64::from(measured_max + viewport) + SLACK
}
