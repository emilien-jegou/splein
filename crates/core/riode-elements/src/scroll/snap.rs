// Responsibility: Snap points — the offsets a snapping viewport settles on after a gesture (T4.5).

//! The plan's ruling: the clamp owns the geometry, snapping is arithmetic in the clamp. Everything
//! here is a pure function of (child rects, extents, mode), which is why every acceptance value is
//! a unit test. The one consumer is the drag release in `gesture.rs`: a released drag or fling
//! settles on the nearest point to where the motion would land on its own.

use super::motion::{Regime, EPS_X};
use riode_core::foundation::{Direction, ResolvedRect};

/// Where a snap point sits on each child.
///
/// The names are CSS `scroll-snap-align`'s. `snap_offset` (the `scroll-padding` of the pair)
/// shifts a `start`/`end` point by that many pixels; `center` ignores it — a centred point has
/// no edge to pad.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ScrollSnap {
    /// No snapping: the release keeps its momentum's own landing.
    #[default]
    None,
    /// Each child's leading edge can align with the viewport's leading edge.
    Start,
    /// Each child's trailing edge can align with the viewport's trailing edge.
    End,
    /// Each child's centre can align with the viewport's centre.
    Center,
}

impl ScrollSnap {
    /// Parses the CSS name.
    ///
    /// An unknown name **panics in debug builds**, naming it, and degrades to
    /// [`ScrollSnap::None`] with a log in release — the same no-crash contract
    /// as the foundation literals. No snapping is the safe fallback: the
    /// release keeps its momentum's own landing, which is what a viewport with
    /// no snap does anyway.
    pub fn parse(name: &str) -> Self {
        match name {
            "none" => Self::None,
            "start" => Self::Start,
            "end" => Self::End,
            "center" => Self::Center,
            other => {
                let msg = format!(
                    "riode: unknown scroll snap `{other}`; the vocabulary is none, start, end, center"
                );
                #[cfg(debug_assertions)]
                panic!("{msg}");
                #[cfg(not(debug_assertions))]
                {
                    tracing::error!("{msg}; snapping is off");
                    Self::None
                }
            }
        }
    }
}

/// Two points closer than this are one point.
const DEDUPE_EPS: f32 = 0.5;

/// The geometry one snap decision reads: the content's laid-out children and the extents they
/// are measured against. A value, not a parameter list — the caller gathers it once from the
/// live refs and the arithmetic stays a method on it.
pub struct SnapGeometry<'a> {
    /// The content box's laid-out children, in window coordinates
    /// (what `ElementRef::child_rects` reads).
    pub child_rects: &'a [ResolvedRect],
    /// The content box's leading edge on the axis, so a child's position in content space is
    /// the difference.
    pub content_lead: f32,
    /// The viewport's extent along the axis.
    pub view_extent: f32,
    /// `content - viewport`, i.e. the largest legal offset.
    pub max: f32,
    /// Which axis the scroll runs on.
    pub direction: Direction,
    /// The gap a `start`/`end` point keeps from the viewport edge, in logical px.
    pub snap_offset: f32,
}

impl SnapGeometry<'_> {
    /// The offsets this viewport may settle on.
    ///
    /// Points are clamped to `[0, max]` and deduped — children that tile flush produce one
    /// point per boundary, not two.
    pub fn offsets(&self, mode: ScrollSnap) -> Vec<f32> {
        if mode == ScrollSnap::None {
            return Vec::new();
        }
        let ceiling = self.max.max(0.0);
        let mut points: Vec<f32> = self
            .child_rects
            .iter()
            .filter_map(|rect| {
                let lead = lead_of(rect, self.direction) - self.content_lead;
                let end = trail_of(rect, self.direction) - self.content_lead;
                let point = match mode {
                    ScrollSnap::None => return None,
                    ScrollSnap::Start => lead - self.snap_offset,
                    ScrollSnap::End => end - self.view_extent + self.snap_offset,
                    ScrollSnap::Center => (lead + end) * 0.5 - self.view_extent * 0.5,
                };
                Some(point.clamp(0.0, ceiling))
            })
            .collect();
        points.sort_by(|a, b| a.total_cmp(b));
        points.dedup_by(|a, b| (*a - *b).abs() < DEDUPE_EPS);
        points
    }
}

/// Where a motion would land on its own, and the nearest snap point to it.
///
/// `regime`/`v`/`lambda` describe the release the caller just created: a fling (`Drive`) lands on
/// its closed-form asymptote — the same point `step_drive` settles on, so the snap decision and
/// the natural stop agree about where "here" is — and a stopped drag lands where it stopped
/// (`v = 0`, any `lambda`). A landing already on a point (within the arrival epsilon) snaps
/// nowhere.
pub fn settle_target(regime: Regime, x: f32, v: f32, lambda: f32, points: &[f32]) -> Option<f32> {
    let landing = match regime {
        Regime::Drive => x + v / lambda,
        _ => x,
    };
    let nearest = points
        .iter()
        .copied()
        .min_by(|a, b| (a - landing).abs().total_cmp(&(b - landing).abs()))?;
    ((nearest - landing).abs() > EPS_X).then_some(nearest)
}

/// The leading edge on `direction`'s axis.
fn lead_of(rect: &ResolvedRect, direction: Direction) -> f32 {
    match direction {
        Direction::Vertical => rect.y,
        Direction::Horizontal => rect.x,
    }
}

/// The trailing edge on `direction`'s axis.
fn trail_of(rect: &ResolvedRect, direction: Direction) -> f32 {
    match direction {
        Direction::Vertical => rect.y + rect.height,
        Direction::Horizontal => rect.x + rect.width,
    }
}

#[cfg(test)]
#[path = "snap_tests.rs"]
mod snap_tests;
