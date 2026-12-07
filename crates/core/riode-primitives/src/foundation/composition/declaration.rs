// Responsibility: What a composed group declares: its space, and the approximations it admits to.

use super::imports::*;
use super::ComposedGroup;
use riode::foundation::{Approximation, Pass, Space};

impl ComposedGroup {
    /// The group's declarations as one trace field: `space=… approximations=…`.
    ///
    /// Formatted here and nowhere else: a trace that spells the same fact two ways is a trace
    /// no one can grep. A group that declares nothing says `exact`, which is a claim worth
    /// being able to see.
    #[must_use]
    pub fn declaration(&self) -> String {
        let space = match self.space {
            Space::Linear => "linear",
            Space::Gamma => "gamma",
        };
        if self.approximations.is_empty() {
            return format!("space={space} approximations=exact");
        }
        let names = self
            .approximations
            .iter()
            .map(|approximation| approximation.name())
            .collect::<Vec<_>>()
            .join(",");
        format!("space={space} approximations={names}")
    }
}

/// Every approximation the group's passes declared, deduplicated, in first-declaration order.
///
/// Two passes making the same approximation are one fact about the group, so it appears once;
/// the trace is read by a person deciding where the error came from, not by a counter.
pub(super) fn approximations(passes: &[&dyn Pass]) -> Vec<Approximation> {
    let mut declared: Vec<Approximation> = Vec::new();
    for approximation in passes
        .iter()
        .flat_map(|pass| pass.approximations().iter().copied())
    {
        if !declared.contains(&approximation) {
            declared.push(approximation);
        }
    }
    declared
}

#[cfg(test)]
mod tests {
    use super::super::imports::*;
    use super::super::test_support::{composite, Probe};
    use super::super::{compose_group, GroupPhase};
        use riode::foundation::{Approximation, Pass};
    use super::super::Fusion;

    /// The group's declaration is a fact about the group, and the trace prints it verbatim.
    ///
    /// Two passes making the same approximation are one fact; a gamma group is not an
    /// approximation, because the wrapper *is* the adaptation.
    #[test]
    fn a_group_declares_its_space_and_its_approximations() {
        let encoded = composite(vec![Probe::plain(), Probe::encoding(), Probe::encoding()]);
        let group = compose_group(&encoded, GroupPhase::Composite, 0, Fusion::Fused);
        assert_eq!(
            group.declaration(),
            "space=linear approximations=encoded-body",
            "a repeated approximation is one fact about the group"
        );

        let gamma = composite(vec![Probe::gamma()]);
        let group = compose_group(&gamma, GroupPhase::Composite, 0, Fusion::Fused);
        assert_eq!(group.declaration(), "space=gamma approximations=exact");
    }

    /// Whether a body encodes to gamma inside itself: the 2.2 round trip the baseline glass
    /// fits its sheen, rim and stroke on.
    fn encodes_its_own_body(wgsl: &str) -> bool {
        wgsl.contains("1.0 / 2.2") && wgsl.contains("vec3<f32>(2.2)")
    }

    /// A shortcut taken silently and one taken deliberately look identical in the output.
    ///
    /// The baseline glass mixes colour in gamma (II.7.6): its fitted constants live there, so
    /// it encodes, mixes and decodes inside its own body instead of declaring `Space::Gamma`,
    /// which would wrap the whole group. That is legitimate *because it is declared* — the
    /// trace prints `approximations=encoded-body` next to the draw. This holds the pair for
    /// every shipped paint, so the next one to reach for `pow(2.2)` has to say so first.
    #[test]
    fn every_body_that_encodes_says_so() {
        let passes: Vec<(&str, Box<dyn Pass>)> = vec![
            ("fill", Box::new(Fill::solid(0xFF8C00))),
            ("stroke", Box::new(Stroke::new(1.5, 0xFFFFFF))),
            ("shadow", Box::new(Shadow::elevation(8.0).normal())),
            ("glass.baseline", Box::new(Glass::builder().frost(20.0).build())),
            (
                "glass.verbatim",
                Box::new(
                    Glass::builder()
                        .backend(GlassBackend::Verbatim)
                        .frost(20.0)
                        .build(),
                ),
            ),
        ];
        for (name, pass) in &passes {
            let declared = pass.approximations().contains(&Approximation::EncodedBody);
            assert_eq!(
                encodes_its_own_body(body_of(pass.as_ref())),
                declared,
                "{name}: a body that encodes to gamma must declare `Approximation::EncodedBody`, \
                 and a body that does not must not claim it"
            );
        }
    }
}
