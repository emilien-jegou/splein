// Responsibility: The boundary policy a layer declares for reads that land outside its capture.

/// What a read outside the capture's rect means.
///
/// A composite pass samples a capture that is a *region*, not the whole surface, and a kernel
/// reaches past its own box: a frost taps outside the silhouette, a lens pulls the surroundings
/// into its rim. Every one of those reads used to be clamped to the edge texel, which is a
/// decision the paint never got to make — it smears the last column of the capture outward, and
/// a caller who wanted the frame's real background there could not ask for it.
///
/// This is the declared half of the `Filter` value (II.10.1): the resolution half says *what
/// grid* the read lands on, this one says *what is there* when it lands outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Boundary {
    /// The capture's edge texel, held outward. The default, and what every paint did before this
    /// was declarable.
    #[default]
    Clamp,
    /// Nothing: a read outside contributes zero. What a paint over a hole in the frame wants,
    /// rather than the hole's edge repeated across it.
    Transparent,
}

impl Boundary {
    /// The lane the composed shader reads. Its order is the shader's `boundary_uv`, so the two
    /// are one table — a new policy is a new id here and a branch there, and the test asserts
    /// that every variant is distinct.
    ///
    /// **Mirror and repeat are deliberately absent, and this is measured rather than assumed.**
    /// Both fold a uv back inside the *texture*, but a capture is a copy of a *rect*, not of the
    /// surface: the texture is surface-sized so it can be addressed in surface uv, and outside
    /// that rect it holds nothing. Folding therefore addresses texels that were never copied —
    /// measured black at the wrapped uv where the same read clamped to the capture's edge returns
    /// the backdrop's own colour (`tests/layer_boundary.rs`). Making them mean anything is a
    /// change to the *copy* (build it with the surface's extent, which is the outset cost II.10.1
    /// already names), not to the read.
    #[must_use]
    pub fn id(self) -> f32 {
        match self {
            Self::Clamp => 0.0,
            Self::Transparent => 1.0,
        }
    }

    /// The word a trace prints, stable enough to grep.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Clamp => "clamp",
            Self::Transparent => "transparent",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Boundary;

    /// Distinct ids: the shader branches on ranges, so two policies sharing one would silently
    /// make one of them unreachable.
    #[test]
    fn every_boundary_has_its_own_lane() {
        let ids: Vec<f32> = [Boundary::Clamp, Boundary::Transparent]
            .into_iter()
            .map(Boundary::id)
            .collect();
        let mut sorted = ids.clone();
        sorted.sort_by(f32::total_cmp);
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len(), "two boundaries share a lane: {ids:?}");
    }

    /// The default is the behaviour every existing paint already had, so adding the field moved no
    /// frame.
    #[test]
    fn the_default_is_the_behaviour_that_was_hard_coded() {
        assert_eq!(Boundary::default(), Boundary::Clamp);
    }
}
