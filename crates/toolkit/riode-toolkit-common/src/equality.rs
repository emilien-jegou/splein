// Responsibility: Comparison policies for projections that must not wake on an equal write.

// A selector that rebuilds a `String` or a `Vec` on every read produces a fresh
// allocation each time, so identity comparison says "changed" forever. The
// policy is explicit because the cheap policies are the default and the
// expensive one is opt-in.

use riode_core::reactive::signal::Signal;

/// How a projection decides whether a new value is the same as the old one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Equality {
    /// Never equal: every write notifies. Today's `Signal::set` behaviour, and
    /// the default because it asks nothing of the value.
    #[default]
    Never,
    /// Equal when the value's [`Same`] implementation says so.
    Shallow,
    /// Always equal: a write is silent. For a value read only at build time.
    Always,
}

impl Equality {
    /// Whether `next` should be treated as equal to `previous`.
    pub fn same<T: Same>(&self, previous: &T, next: &T) -> bool {
        match self {
            Equality::Never => false,
            Equality::Always => true,
            Equality::Shallow => previous.same(next),
        }
    }
}

/// Structural comparison for the types a projection actually produces.
///
/// Rust has no reflection, so "deep" comparison is not a separate policy: it is
/// whatever this impl says for the type. A struct with a meaningful comparison
/// implements it once and every policy agrees.
pub trait Same {
    /// Whether the two values are interchangeable.
    fn same(&self, other: &Self) -> bool;
}

macro_rules! impl_same_copy {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Same for $ty {
                fn same(&self, other: &Self) -> bool {
                    self == other
                }
            }
        )*
    };
}

impl_same_copy!(
    bool, char, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, String,
);

impl Same for f32 {
    fn same(&self, other: &Self) -> bool {
        // NaN equals NaN here: a projection that keeps producing NaN did not
        // change, and waking on it would loop.
        self.to_bits() == other.to_bits()
    }
}

impl Same for f64 {
    fn same(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Same for &'static str {
    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl<T: Same> Same for Vec<T> {
    fn same(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a.same(b))
    }
}

impl<T: Same> Same for Option<T> {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.same(b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl<T: Same, const N: usize> Same for [T; N] {
    fn same(&self, other: &Self) -> bool {
        self.iter().zip(other.iter()).all(|(a, b)| a.same(b))
    }
}

impl<T: Same> Same for (T, T) {
    fn same(&self, other: &Self) -> bool {
        self.0.same(&other.0) && self.1.same(&other.1)
    }
}

/// Writes `value` only when `equality` says it differs from the current one.
///
/// A free function rather than a `Signal` method because adding an inherent
/// impl to `Signal` means changing `riode-core`, and this is toolkit policy, not
/// core semantics. Returns whether the write happened.
pub fn set_eq<T: Same + Clone + 'static>(
    signal: &Signal<T>,
    value: T,
    equality: Equality,
) -> bool {
    let current = signal.get();
    if equality.same(&current, &value) {
        return false;
    }
    signal.set(value);
    true
}
