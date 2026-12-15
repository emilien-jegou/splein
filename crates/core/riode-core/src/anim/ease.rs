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

/// The overshoot constant shared by the back family: the `1.70158` of the CSS
/// `cubic-bezier` shorthand, which is what makes the settle read as a wind-up and not a wobble.
const BACK: f32 = 1.701_58;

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
    /// Holds `count` discrete steps, never interpolating between them — CSS's `steps(n)`.
    ///
    /// The quantiser an authored ticking counter or marquee needs: `(t * n).floor() / n` gives the
    /// step the clock is in, and the last step lands exactly on 1, so a stepped animation does not
    /// stop one short of its target.
    Steps(u32),
    /// Winds back past the start before accelerating.
    InBack,
    /// Overshoots past the target, then settles.
    OutBack,
    /// Anticipates through the first half, overshoots through the second.
    InOutBack,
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
            Ease::Steps(count) => {
                if count == 0 {
                    // Not a step curve; the grammar refuses `steps(0)`, and a value built by hand
                    // degrades to the smooth curve rather than to a division by zero.
                    return t;
                }
                let steps = count as f32;
                (t * steps).floor() / steps
            }
            Ease::InBack => {
                let c = BACK;
                (c + 1.0) * t * t * t - c * t * t
            }
            Ease::OutBack => {
                let shifted = t - 1.0;
                1.0 + (BACK + 1.0) * shifted * shifted * shifted + BACK * shifted * shifted
            }
            Ease::InOutBack => {
                // The symmetric fold uses its own constant: the same overshoot over half the
                // distance would be twice as far, which reads as a bounce rather than a wind-up.
                let c = BACK * 1.525;
                if t < 0.5 {
                    let doubled = t * 2.0;
                    doubled * doubled * ((c + 1.0) * doubled - c) * 0.5
                } else {
                    let doubled = (t - 1.0) * 2.0;
                    (doubled * doubled * ((c + 1.0) * doubled + c) + 2.0) * 0.5
                }
            }
            Ease::Curve(curve) => curve.sample(t),
        }
    }

    /// A custom cubic-bezier easing, specified by its two control points.
    pub fn curve(mut curve: Curve) -> Self {
        // x is clamped by the spec; y is free (overshoot is the point).
        curve.x1 = curve.x1.clamp(0.0, 1.0);
        curve.x2 = curve.x2.clamp(0.0, 1.0);
        Self::Curve(curve)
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

    /// The curves [`Ease::parse`] accepts, as one sentence.
    ///
    /// Sourced from the grammar rather than restated here: the diagnostics below name every
    /// curve a `view!` attribute accepts, so adding a curve cannot leave a refusal message
    /// pointing at a vocabulary the grammar no longer has.
    const EXPECTED: &'static str = riode_grammar::transition::Ease::VOCABULARY;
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
            Parsed::Steps { count } => Self::Steps(count),
            Parsed::InBack => Self::InBack,
            Parsed::OutBack => Self::OutBack,
            Parsed::InOutBack => Self::InOutBack,
            Parsed::Curve { x1, y1, x2, y2 } => {
                Self::curve(Curve {
                    x1: x1.get(),
                    y1: y1.get(),
                    x2: x2.get(),
                    y2: y2.get(),
                })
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
            (Self::Steps(a), Self::Steps(b)) => a == b,
            _ => core::mem::discriminant(self) == core::mem::discriminant(other),
        }
    }
}

impl std::str::FromStr for Ease {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Self::parse(s)
            .ok_or_else(|| format!("invalid ease `{s}`; expected {}", Self::EXPECTED))
    }
}

impl From<&str> for Ease {
    fn from(s: &str) -> Self {
        match Self::parse(s) {
            Some(e) => e,
            // Same no-crash contract as foundation literals: sentinel +
            // loud log. Never panics, in any profile.
            None => {
                tracing::error!(
                    "riode: invalid ease `{s}`; expected {}; using out-cubic",
                    Self::EXPECTED
                );
                Self::default()
            }
        }
    }
}
