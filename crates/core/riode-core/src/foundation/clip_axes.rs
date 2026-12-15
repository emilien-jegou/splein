// Responsibility: Which axes a node's clip cuts, and the region a chain of them admits.
//
// Two halves of one question. `ClipAxes` is what an author writes (`clip`, `clip_x`, `clip_y`); `Clip`
// is what a walk carries down, and it states "nothing cuts this axis" as a variant rather than as an
// infinite extent. A rect cannot say that: `f32::INFINITY` is a number, so every consumer has to
// remember that it is a sentinel. That is why the walk carries a `Clip` and the one scissor that
// still wants a rect asks [`Clip::to_unbounded_rect`] for it (`roadmap/audit-defensive.md` D2).

use super::geometry::{Point, ResolvedRect};

/// The axes one node's clip applies to.
///
/// One value rather than two booleans beside a `clip` bool, because "clip" and "which axes" are the
/// same question asked at different precision: keeping both would be two sources of truth that
/// disagree exactly when someone writes `clip` and `clip_x` on the same box.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClipAxes {
    /// Cut anything outside the box horizontally.
    pub x: bool,
    /// Cut anything outside the box vertically.
    pub y: bool,
}

/// One axis of a clip: the extent a chain admits, or the whole axis.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ClipSpan {
    /// Nothing cuts this axis. A shadow escaping a horizontally clipped strip keeps its height.
    Unbounded,
    /// The admitted extent. `start <= end` always; an empty span admits nothing.
    Span { start: f32, end: f32 },
}

impl ClipSpan {
    /// The whole axis.
    pub const UNBOUNDED: Self = Self::Unbounded;

    /// The extent `origin .. origin + extent`, ordered.
    fn over(origin: f32, extent: f32) -> Self {
        let end = origin + extent.max(0.0);
        Self::Span { start: origin, end }
    }

    /// Whether nothing cuts this axis.
    pub fn is_unbounded(self) -> bool {
        matches!(self, Self::Unbounded)
    }

    /// Whether this span admits no area at all.
    pub fn is_empty(self) -> bool {
        match self {
            Self::Unbounded => false,
            Self::Span { start, end } => end <= start,
        }
    }

    /// Whether `at` lies inside, both edges inclusive. An empty span admits nothing, not even the
    /// point it collapsed onto.
    pub fn contains(self, at: f32) -> bool {
        match self {
            Self::Unbounded => true,
            Self::Span { start, end } => !self.is_empty() && start <= at && at <= end,
        }
    }

    /// This span cut back to `origin .. origin + extent`.
    fn narrow(self, origin: f32, extent: f32) -> Self {
        match self {
            Self::Unbounded => Self::over(origin, extent),
            Self::Span { start, end } => {
                let start = start.max(origin);
                let end = end.min(origin + extent.max(0.0));
                Self::Span {
                    start,
                    end: end.max(start),
                }
            }
        }
    }

    /// Whether `other` lies inside this span. An unbounded span is inside nothing.
    pub fn admits(self, other: Self) -> bool {
        match (self, other) {
            (Self::Unbounded, _) => true,
            (Self::Span { .. }, Self::Unbounded) => false,
            (
                Self::Span { start, end },
                Self::Span {
                    start: inner_start,
                    end: inner_end,
                },
            ) => start <= inner_start && inner_end <= end,
        }
    }

    /// `origin`/`extent` for a consumer that carries a rect, `unbounded` standing in for a whole axis.
    fn as_rect_half(self, unbounded: (f32, f32)) -> (f32, f32) {
        match self {
            Self::Unbounded => unbounded,
            Self::Span { start, end } => (start, end - start),
        }
    }

    /// `origin`/`extent` cut back to this span.
    fn restrict(self, origin: f32, extent: f32) -> (f32, f32) {
        match self {
            Self::Unbounded => (origin, extent),
            Self::Span { start, end } => {
                let cut_start = origin.max(start);
                let cut_end = (origin + extent.max(0.0)).min(end);
                (cut_start, (cut_end - cut_start).max(0.0))
            }
        }
    }
}

/// The region a chain of clips admits: one span per axis.
///
/// Built by [`ClipAxes::bound`] and narrowed by [`ClipAxes::narrow`], so the axes are answered once,
/// where the author wrote them, and every later consumer reads a region instead of re-deriving an
/// intersection and hoping it remembered which axis was cut.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Clip {
    /// The extent admitted horizontally.
    pub x: ClipSpan,
    /// The extent admitted vertically.
    pub y: ClipSpan,
}

impl Clip {
    /// Nothing is cut: every point and every rect is inside.
    pub const UNBOUNDED: Self = Self {
        x: ClipSpan::UNBOUNDED,
        y: ClipSpan::UNBOUNDED,
    };

    /// Whether no axis is cut.
    pub fn is_unbounded(self) -> bool {
        self.x.is_unbounded() && self.y.is_unbounded()
    }

    /// Whether this region admits no area at all.
    pub fn is_empty(self) -> bool {
        self.x.is_empty() || self.y.is_empty()
    }

    /// Whether `point` is inside both spans.
    pub fn contains_point(self, point: Point) -> bool {
        self.x.contains(point.x) && self.y.contains(point.y)
    }

    /// Whether `other` lies inside this region — the test a nested shift asks of another shift.
    pub fn contains_rect(self, other: &Clip) -> bool {
        self.x.admits(other.x) && self.y.admits(other.y)
    }

    /// This region as a rect, with an uncut axis written as an infinite extent.
    ///
    /// The one place the sentinel still exists, and it exists for one consumer: a scissor that has
    /// always been `min`/`max` against a rect and reads an infinity as "no bound". Everything that
    /// walks the tree uses [`Clip::restrict`] instead.
    ///
    /// It stays: `roadmap/audit-defensive.md` records D2 step 2 — a `Px` extent on `ResolvedRect` —
    /// as dropped by the owner, because a clamp no reader can observe is not worth its call sites.
    pub fn to_unbounded_rect(self) -> ResolvedRect {
        let (x, width) = self.x.as_rect_half((f32::NEG_INFINITY, f32::INFINITY));
        let (y, height) = self.y.as_rect_half((f32::NEG_INFINITY, f32::INFINITY));
        ResolvedRect::builder()
            .x(x)
            .y(y)
            .width(width)
            .height(height)
            .build()
    }

    /// `rect` cut back to this region, on the axes it narrows. An uncut axis keeps `rect`'s extent.
    pub fn restrict(self, rect: &ResolvedRect) -> ResolvedRect {
        let (x, width) = self.x.restrict(rect.x, rect.width);
        let (y, height) = self.y.restrict(rect.y, rect.height);
        ResolvedRect::builder()
            .x(x)
            .y(y)
            .width(width)
            .height(height)
            .build()
    }
}

impl ClipAxes {
    /// Cut nothing: the default, and what `clip=false` means.
    pub const NONE: Self = Self { x: false, y: false };
    /// Cut both axes, which is what `clip` states and what a scroll container needs.
    pub const BOTH: Self = Self { x: true, y: true };
    /// Cut horizontally only.
    pub const X: Self = Self { x: true, y: false };
    /// Cut vertically only.
    pub const Y: Self = Self { x: false, y: true };

    /// Whether either axis is cut. The truthiness every walker that only needs "is there a clip"
    /// asks for.
    pub fn any(self) -> bool {
        self.x || self.y
    }

    /// Whether both axes are cut, i.e. whether the clip is a plain rectangular one.
    pub fn is_both(self) -> bool {
        self.x && self.y
    }

    /// The same value with one axis set. `clip-x=on` is this, and so is `clip` (both axes).
    pub fn with_axis(mut self, horizontal: bool, on: bool) -> Self {
        if horizontal {
            self.x = on;
        } else {
            self.y = on;
        }
        self
    }

    /// The first region of a chain: `rect` over the axes this clip covers, the whole axis on the
    /// others.
    ///
    /// An uncut axis is a variant, not an infinite extent. A finite "parent extent" there would be
    /// exactly the bug this feature exists to avoid — a shadow escaping upward from a horizontally
    /// clipped strip would be cut by the strip's own height.
    pub fn bound(self, rect: &ResolvedRect) -> Clip {
        Clip {
            x: if self.x {
                ClipSpan::over(rect.x, rect.width)
            } else {
                ClipSpan::UNBOUNDED
            },
            y: if self.y {
                ClipSpan::over(rect.y, rect.height)
            } else {
                ClipSpan::UNBOUNDED
            },
        }
    }

    /// `outer` narrowed by `rect` on the axes this clip covers, keeping `outer` on the others.
    ///
    /// This is the whole reason the axes travel with the region: an uncut axis keeps the outer
    /// span, so no consumer has to remember which axis was cut in order to intersect correctly.
    pub fn narrow(self, outer: Clip, rect: &ResolvedRect) -> Clip {
        Clip {
            x: if self.x {
                outer.x.narrow(rect.x, rect.width)
            } else {
                outer.x
            },
            y: if self.y {
                outer.y.narrow(rect.y, rect.height)
            } else {
                outer.y
            },
        }
    }
}

impl From<bool> for ClipAxes {
    fn from(on: bool) -> Self {
        if on {
            Self::BOTH
        } else {
            Self::NONE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::builder().x(x).y(y).width(w).height(h).build()
    }

    #[test]
    fn one_axis_cuts_and_the_other_stays_unbounded() {
        let strip = rect(0.0, 0.0, 200.0, 40.0);
        let bounded = ClipAxes::X.bound(&strip);
        assert_eq!(
            bounded.x,
            ClipSpan::Span {
                start: 0.0,
                end: 200.0
            }
        );
        assert!(
            bounded.y.is_unbounded(),
            "a horizontal clip never bounds the vertical"
        );
        assert!(!Clip::UNBOUNDED.is_empty());
    }

    #[test]
    fn narrowing_keeps_the_uncut_axis_of_the_outer_region() {
        // A shadow above the strip lives at y = -20; a horizontal clip must not touch it.
        let outer = ClipAxes::X.bound(&rect(0.0, -1000.0, 1000.0, 2000.0));
        let strip = rect(0.0, 0.0, 200.0, 40.0);
        let narrowed = ClipAxes::X.narrow(outer, &strip);
        assert_eq!(
            narrowed.x,
            ClipSpan::Span {
                start: 0.0,
                end: 200.0
            }
        );
        assert!(narrowed.y.is_unbounded());
        // Restricting a rect by it leaves the vertical extent alone.
        let shadow = rect(10.0, -20.0, 20.0, 30.0);
        assert_eq!(narrowed.restrict(&shadow), shadow);
    }

    #[test]
    fn both_axes_are_a_plain_intersection() {
        let outer = rect(0.0, 0.0, 100.0, 100.0);
        let inner = rect(50.0, -10.0, 100.0, 40.0);
        let clip = ClipAxes::BOTH.narrow(ClipAxes::BOTH.bound(&outer), &inner);
        assert_eq!(clip.restrict(&outer), outer.intersect(&inner));
        assert!(ClipAxes::from(true).is_both());
        assert!(!ClipAxes::NONE.any());
        assert!(ClipAxes::Y.any() && !ClipAxes::Y.is_both());
    }

    #[test]
    fn one_axis_can_be_set_without_touching_the_other() {
        let axes = ClipAxes::NONE.with_axis(true, true);
        assert_eq!(axes, ClipAxes::X);
        assert_eq!(axes.with_axis(false, true), ClipAxes::BOTH);
        assert_eq!(axes.with_axis(true, false), ClipAxes::NONE);
    }

    #[test]
    fn a_collapsed_span_admits_nothing_not_even_its_own_edge() {
        // The bug this pins: a clip scrolled entirely away sat exactly on the point it collapsed
        // onto and answered yes, so a child that was not visible stole the click.
        let collapsed = ClipAxes::BOTH.bound(&rect(10.0, 10.0, 0.0, 0.0));
        assert!(collapsed.is_empty());
        assert!(!collapsed.contains_point(Point::new(10.0, 10.0)));
        assert!(collapsed.restrict(&rect(0.0, 0.0, 100.0, 100.0)).is_empty());
    }

    #[test]
    fn containment_is_the_nested_shift_test() {
        let outer = ClipAxes::BOTH.bound(&rect(0.0, 0.0, 100.0, 100.0));
        let inner = ClipAxes::BOTH.bound(&rect(10.0, 10.0, 20.0, 20.0));
        assert!(outer.contains_rect(&inner));
        assert!(!inner.contains_rect(&outer));
        // An unbounded axis is inside anything; a bounded one is not inside nothing.
        assert!(Clip::UNBOUNDED.contains_rect(&outer));
        assert!(!outer.contains_rect(&Clip::UNBOUNDED));
    }
}
