// Responsibility: Probes for `hash_descriptor` — every declared fact that picks a shader moves the
// digest, and the facts that are values rather than code leave it alone.

use super::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

/// A pass whose every declared fact is a field, so a probe can move exactly one.
struct Probe {
    body: &'static str,
    lanes: usize,
    needs: Needs,
    blend: BlendMode,
    space: Space,
    revision: u64,
}

impl Probe {
    fn plain() -> Self {
        Self {
            body: "fn probe() -> vec4f { return vec4f(1.0); }",
            lanes: 1,
            needs: Needs::NONE,
            blend: BlendMode::Normal,
            space: Space::Linear,
            revision: 0,
        }
    }

    fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        hash_descriptor(self, &mut h);
        h.finish()
    }
}

impl Pass for Probe {
    fn body(&self) -> &'static str {
        self.body
    }
    fn param_lanes(&self) -> usize {
        self.lanes
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        self.needs
    }
    fn blend_mode(&self) -> BlendMode {
        self.blend
    }
    fn space(&self) -> Space {
        self.space
    }
    fn revision(&self) -> u64 {
        self.revision
    }
}

/// One definition of "the same program" means every code fact counts.
///
/// The two enumerations this replaced — the chunk key and the engine's material cache — disagreed on
/// `space`, and the disagreement was live: `compose_group` emits the gamma wrapping from it, so two
/// paints that differed only in a pass's declared space shared one compiled module. A fact this
/// digest ignores is a cache hit for a program that changed.
#[test]
fn every_declared_code_fact_moves_the_digest() {
    let base = Probe::plain().digest();

    let other_body = Probe {
        body: "fn probe() -> vec4f { return vec4f(0.25); }",
        ..Probe::plain()
    };
    let other_lanes = Probe {
        lanes: 2,
        ..Probe::plain()
    };
    let other_needs = Probe {
        needs: Needs::CONTENT,
        ..Probe::plain()
    };
    let other_blend = Probe {
        blend: BlendMode::Multiply,
        ..Probe::plain()
    };
    let other_space = Probe {
        space: Space::Gamma,
        ..Probe::plain()
    };

    let digests = [
        ("body", other_body.digest()),
        ("param_lanes", other_lanes.digest()),
        ("needs", other_needs.digest()),
        ("blend_mode", other_blend.digest()),
        ("space", other_space.digest()),
    ];
    for (fact, digest) in digests {
        assert_ne!(base, digest, "a pass differing only in `{fact}` kept the same digest");
    }
    // ...and they are five facts, not one: no two of them collapse into the same digest.
    let mut seen = digests.map(|(_, digest)| digest).to_vec();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 5, "two declared facts hashed to one digest");
}

/// What is *not* code stays out: `revision` is an instance's state, and the chunk key adds it.
#[test]
fn state_is_not_part_of_the_program() {
    let changed = Probe {
        revision: 7,
        ..Probe::plain()
    };
    assert_eq!(
        Probe::plain().digest(),
        changed.digest(),
        "a revision is the chunk key's business, not the module's"
    );
}
