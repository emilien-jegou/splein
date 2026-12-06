// Responsibility: The easing-curve vocabulary — the named curves and the custom cubic-bezier
// spelling — as words this grammar and the value type both read.

use super::super::{text, Finite};

/// The named easing curves, plus a custom cubic-bezier.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Ease {
    /// Unaccelerated straight-line interpolation.
    Linear,
    /// Accelerates into the target.
    InCubic,
    /// Arrives fast, then decelerates.
    OutCubic,
    /// Accelerates through the first half, decelerates through the second.
    InOutCubic,
    /// Strong deceleration for snappy arrivals.
    OutQuint,
    /// Symmetric quintic acceleration and deceleration.
    InOutQuint,
    /// Covers most of the distance immediately, then glides.
    OutExpo,
    /// CSS's `cubic-bezier(x1, y1, x2, y2)`. The value's constructor clamps `x`
    /// to `0..=1`; `y` is free, so a `y` outside it overshoots.
    Curve {
        /// First control point, progress axis.
        x1: Finite,
        /// First control point, value axis.
        y1: Finite,
        /// Second control point, progress axis.
        x2: Finite,
        /// Second control point, value axis.
        y2: Finite,
    },
}

impl Ease {
    /// The curve words, stated once — the doc comments and error messages cite
    /// this, they do not restate it.
    pub const VOCABULARY: &'static str = "`linear`, `in-cubic`/`ease-in`, `out-cubic`/`ease-out`, \
         `in-out-cubic`/`ease-in-out`, `out-quint`, `in-out-quint`, `out-expo`, or \
         `cubic-bezier(x1, y1, x2, y2)`";

    /// A curve from its word, case- and `_`-insensitive. The empty word is the
    /// default curve, which is what lets `300ms` alone name a transition.
    pub fn parse(word: &str) -> Option<Self> {
        match text::normalize(word).as_str() {
            "linear" => Some(Self::Linear),
            "in-cubic" | "ease-in" | "incubic" | "in" => Some(Self::InCubic),
            "out-cubic" | "ease-out" | "outcubic" | "out" | "" => Some(Self::OutCubic),
            "in-out-cubic" | "ease-in-out" | "inoutcubic" | "in-out" => Some(Self::InOutCubic),
            "out-quint" | "outquint" => Some(Self::OutQuint),
            "in-out-quint" | "inoutquint" => Some(Self::InOutQuint),
            "out-expo" | "outexpo" | "expo" => Some(Self::OutExpo),
            custom => curve(custom),
        }
    }
}

/// `cubic-bezier(0.4, 0, 0.2, 1)` — four numbers, nothing else.
fn curve(word: &str) -> Option<Ease> {
    let inner = word.strip_prefix("cubic-bezier(")?.strip_suffix(')')?;
    let numbers = text::list(inner)
        .iter()
        .map(|item| text::number(item))
        .collect::<Option<Vec<Finite>>>()?;
    match numbers.as_slice() {
        [x1, y1, x2, y2] => Some(Ease::Curve {
            x1: *x1,
            y1: *y1,
            x2: *x2,
            y2: *y2,
        }),
        _ => None,
    }
}

