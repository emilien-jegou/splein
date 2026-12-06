// Single responsibility: Named easing curves mapping linear progress onto eased progress.

/// Cubic ease-in curve.
#[inline]
fn cubic_in(t: f32) -> f32 {
    t * t * t
}

/// Quintic ease-in curve.
#[inline]
fn quintic_in(t: f32) -> f32 {
    t * t * t * t * t
}

/// Folds a one-directional curve into a symmetric accelerate-then-decelerate curve.
#[inline]
fn in_out(t: f32, curve: impl Fn(f32) -> f32) -> f32 {
    if t < 0.5 {
        curve(t * 2.0) * 0.5
    } else {
        1.0 - curve((1.0 - t) * 2.0) * 0.5
    }
}

/// A custom cubic-bezier easing: CSS's `cubic-bezier(x1, y1, x2, y2)`.
///
/// The x coordinates are the control points along progress, the y ones along
/// the eased value. x is clamped to `[0, 1]` by the spec; y is free, so a y
/// outside `0..=1` overshoots. Sampling solves the curve for x by bisection —
/// a cubic-bezier is monotonic in x for x in `[0, 1]`, so bisection converges
/// and never overshoots the solve.
#[derive(Copy, Clone, Debug)]
pub struct Curve {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl Curve {
    /// The eased value for linear progress `t`.
    pub fn sample(self, t: f32) -> f32 {
        if !t.is_finite() {
            return 0.0;
        }
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        // Solve bezier-x(t) = t by bisection, then read bezier-y at that t.
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            if self.x_at(mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        self.y_at((lo + hi) * 0.5)
    }

    /// The curve's x coordinate at bezier parameter `p`.
    fn x_at(self, p: f32) -> f32 {
        self.bezier(p, self.x1, self.x2)
    }

    /// The curve's y coordinate at bezier parameter `p`.
    fn y_at(self, p: f32) -> f32 {
        self.bezier(p, self.y1, self.y2)
    }

    /// One cubic-bezier axis: endpoints 0 and 1, control points `c1`/`c2`.
    fn bezier(self, p: f32, c1: f32, c2: f32) -> f32 {
        let one_minus = 1.0 - p;
        3.0 * one_minus * one_minus * p * c1
            + 3.0 * one_minus * p * p * c2
            + p * p * p
    }
}

/// Named easing curves interpolating normalized progress.
///
/// `PartialEq` compares custom curves exactly: two `Curve`s built from the
/// same literals are bitwise equal, and easing curves are never the product
/// of arithmetic that would make equal-looking values differ.
#[derive(Copy, Clone, Debug, Default)]
pub enum Ease {
    /// Unaccelerated straight-line interpolation.
    Linear,
    /// Accelerates slowly into the target.
    InCubic,
    /// Arrives fast, then decelerates into the target.
    #[default]
    OutCubic,
    /// Accelerates through the first half and decelerates through the second.
    InOutCubic,
    /// Strong deceleration for snappy arrivals.
    OutQuint,
    /// Symmetric quintic acceleration and deceleration.
    InOutQuint,
    /// Covers most of the distance almost immediately, then glides to rest.
    OutExpo,
    /// A custom cubic-bezier — CSS's `cubic-bezier(...)` (A4).
    Curve(Curve),
}

impl Ease {
    /// Maps linear progress in 0..=1 onto its eased value, clamping out-of-range input.
    #[inline]
    pub fn sample(self, t: f32) -> f32 {
        if !t.is_finite() {
            return 0.0;
        }
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::InCubic => cubic_in(t),
            Ease::OutCubic => 1.0 - cubic_in(1.0 - t),
            Ease::InOutCubic => in_out(t, cubic_in),
            Ease::OutQuint => 1.0 - quintic_in(1.0 - t),
            Ease::InOutQuint => in_out(t, quintic_in),
            Ease::OutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - (-10.0 * t).exp2()
                }
            }
            Ease::Curve(curve) => curve.sample(t),
        }
    }

    /// A custom cubic-bezier easing — the constructor CSS's
    /// `cubic-bezier(x1, y1, x2, y2)` names.
    pub fn curve(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        // x is clamped by the spec; y is free (overshoot is the point).
        let clamp01 = |v: f32| v.clamp(0.0, 1.0);
        Self::Curve(Curve {
            x1: clamp01(x1),
            y1,
            x2: clamp01(x2),
            y2,
        })
    }
}

impl Ease {
    /// Parses the curve vocabulary — `linear`, `in-cubic`/`ease-in`,
    /// `out-cubic`/`ease-out` (the default), `in-out-cubic`/`ease-in-out`,
    /// `out-quint`, `in-out-quint`, `out-expo`, and `cubic-bezier(x1, y1, x2, y2)`.
    /// Case-insensitive; underscores read as hyphens.
    ///
    /// The vocabulary lives in `riode_grammar::transition::Ease` and is shared
    /// with the `transition!` macro, so a curve a `view!` attribute accepts is a
    /// curve this function accepts — the drift between those two paths is what
    /// `roadmap/grammars.md` exists to end.
    pub fn parse(s: &str) -> Option<Self> {
        riode_grammar::transition::Ease::parse(s).map(Self::from)
    }
}

/// Renders a parsed curve. The custom one goes through [`Ease::curve`] so the
/// `x ∈ [0, 1]` clamp stays the value's contract: the grammar reports what the
/// author wrote, the type decides what that is allowed to mean.
impl From<riode_grammar::transition::Ease> for Ease {
    fn from(ease: riode_grammar::transition::Ease) -> Self {
        use riode_grammar::transition::Ease as Parsed;
        match ease {
            Parsed::Linear => Self::Linear,
            Parsed::InCubic => Self::InCubic,
            Parsed::OutCubic => Self::OutCubic,
            Parsed::InOutCubic => Self::InOutCubic,
            Parsed::OutQuint => Self::OutQuint,
            Parsed::InOutQuint => Self::InOutQuint,
            Parsed::OutExpo => Self::OutExpo,
            Parsed::Curve { x1, y1, x2, y2 } => {
                Self::curve(x1.get(), y1.get(), x2.get(), y2.get())
            }
        }
    }
}

impl PartialEq for Ease {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Curve(a), Self::Curve(b)) => {
                a.x1 == b.x1 && a.y1 == b.y1 && a.x2 == b.x2 && a.y2 == b.y2
            }
            _ => core::mem::discriminant(self) == core::mem::discriminant(other),
        }
    }
}

impl std::str::FromStr for Ease {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::parse(s).ok_or_else(|| format!("invalid ease `{s}`; expected linear, in-cubic, out-cubic, in-out-cubic, out-quint, in-out-quint, or out-expo"))
    }
}

impl From<&str> for Ease {
    fn from(s: &str) -> Self {
        match Self::parse(s) {
            Some(e) => e,
            // Same no-crash contract as foundation literals: sentinel +
            // loud log. Never panics, in any profile.
            None => {
                tracing::error!("riode: invalid ease `{s}`; expected linear, in-cubic, out-cubic, in-out-cubic, out-quint, in-out-quint, or out-expo; using out-cubic");
                Self::default()
            }
        }
    }
}

#[cfg(test)]
mod curve_tests {
    use super::*;
    use super::super::transition::Transition;

    #[test]
    fn anchors_hold_at_the_ends() {
        let e = Ease::curve(0.4, 0.0, 0.2, 1.0);
        assert_eq!(e.sample(0.0), 0.0);
        assert_eq!(e.sample(1.0), 1.0);
        assert_eq!(e.sample(-0.5), 0.0);
        assert_eq!(e.sample(1.5), 1.0);
    }

    #[test]
    fn the_material_curve_matches_its_published_anchors() {
        // CSS's `cubic-bezier(0.4, 0, 0.2, 1)`: slow start, fast middle,
        // gentle settle. At midpoint progress the curve is near 0.8.
        let mid = Ease::curve(0.4, 0.0, 0.2, 1.0).sample(0.5);
        assert!((0.68..=0.88).contains(&mid), "midpoint was {mid}");
    }

    #[test]
    fn an_overshooting_y_leaves_the_unit_interval() {
        // `cubic-bezier(0.34, 1.56, 0.64, 1)` — the material "bounce" curve.
        let e = Ease::curve(0.34, 1.56, 0.64, 1.0);
        assert!(
            e.sample(0.8) > 1.0,
            "an overshooting curve exceeds 1 before settling: {}",
            e.sample(0.8)
        );
        assert_eq!(e.sample(1.0), 1.0, "it still lands exactly");
    }

    #[test]
    fn x_clamps_but_y_does_not() {
        let clamped = Ease::curve(1.7, 0.0, 0.2, 1.0);
        assert_eq!(clamped, Ease::curve(1.0, 0.0, 0.2, 1.0));
        assert_ne!(Ease::curve(0.0, 1.7, 0.0, 1.0), Ease::curve(0.0, 1.0, 0.0, 1.0));
    }

    #[test]
    fn parse_accepts_the_css_spelling() {
        let e = Ease::parse("cubic-bezier(0.4, 0, 0.2, 1)").expect("the css spelling parses");
        assert_eq!(e, Ease::curve(0.4, 0.0, 0.2, 1.0));
        assert!(Ease::parse("cubic-bezier(0.4, 0, 0.2)").is_none(), "three numbers are not a curve");
        assert!(Ease::parse("cubic-bezier(0.4, 0, 0.2, 1, 9)").is_none(), "five numbers are not a curve");
    }

    #[test]
    fn a_transition_string_carries_a_curve_and_a_duration() {
        let t = Transition::parse("cubic-bezier(0.4, 0, 0.2, 1) 250ms").expect("curve + duration parses");
        assert_eq!(t, Transition::ease(0.25).curve(Ease::curve(0.4, 0.0, 0.2, 1.0)));
        let bare = Transition::parse("cubic-bezier(0.4, 0, 0.2, 1)").expect("a bare curve parses");
        assert_eq!(bare, Transition::ease(0.3).curve(Ease::curve(0.4, 0.0, 0.2, 1.0)));
    }
}
