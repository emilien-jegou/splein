// Responsibility: `Fusion` — what the composer is allowed to fuse, as a value rather than a switch.

/// What the composer may fuse.
///
/// A parameter, not a process-wide switch: the partition has two readers — the composer, which
/// builds one module per group, and the runner, which draws one pass per group — and the two must
/// agree or a chain draws the wrong module. Passing the same value to both is the only way they
/// cannot disagree, and it keeps two renderers in one process from un-fusing each other.
///
/// Fusion is an optimization, so the way to prove it does not change the picture is to be able to
/// turn it off: under [`Fusion::OnePerPass`] every pass materialises, and a probe can compare that
/// frame against the fused one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fusion {
    /// Consecutive passes share a draw until one of them needs what the draw cannot give it.
    #[default]
    Fused,
    /// Every pass of a phase is a group of its own: the reference partition.
    OnePerPass,
}

impl Fusion {
    /// The partition a renderer's reference arm asks for.
    pub fn of(reference: bool) -> Self {
        if reference {
            Fusion::OnePerPass
        } else {
            Fusion::Fused
        }
    }
}
