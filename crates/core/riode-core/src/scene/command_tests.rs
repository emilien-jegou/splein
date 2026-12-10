// Responsibility: Probes for paint-chain cache identity — an equivalent chain must reuse, and a changed value must not.

use super::*;
use crate::foundation::{Chain, Geo, LayerPaint, Pass};
use std::cell::Cell;
use std::rc::Rc;

/// A body a `Stateful` pass compiles; a compile-time static, so its address is stable.
const STATEFUL_BODY: &str = "fn stateful() -> vec4f { return vec4f(1.0); }";

/// A pass whose uniform is a constant: its identity is purely structural.
struct Flat;

impl Pass for Flat {
    fn body(&self) -> &'static str {
        "fn flat() -> vec4f { return vec4f(0.5); }"
    }
    fn param_lanes(&self) -> usize {
        1
    }
    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = 0.5;
    }
}

/// A pass that reads a value behind a mutable handle — the case a structural key cannot see.
struct Stateful {
    value: Rc<Cell<u64>>,
}

impl Pass for Stateful {
    fn body(&self) -> &'static str {
        STATEFUL_BODY
    }
    fn param_lanes(&self) -> usize {
        1
    }
    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = self.value.get() as f32;
    }
    fn revision(&self) -> u64 {
        self.value.get()
    }
}

fn rect() -> ResolvedRect {
    ResolvedRect::new(0.0, 0.0, 100.0, 100.0)
}

/// One surface whose underlay is `chain`, so the command carries the chain's key.
fn surface(chain: Chain) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect: rect(),
        extent: rect(),
        paint: LayerPaint {
            underlay: Some(chain),
            ..LayerPaint::default()
        },
    }
}

/// A repaint re-authors paint. That must be a cache hit, or every repaint re-encodes the chunk.
#[test]
fn a_rebuilt_chain_of_the_same_programs_reuses_the_key() {
    let first = hash_commands(&[surface(Chain::collect(vec![Flat]))]);
    let second = hash_commands(&[surface(Chain::collect(vec![Flat]))]);
    assert_eq!(
        first, second,
        "an equivalent chain allocated afresh hashed as different paint"
    );
}

/// What the chain *is* still decides the key: a different program is different paint.
#[test]
fn a_different_program_is_a_different_key() {
    let value = Rc::new(Cell::new(7));
    let flat = hash_commands(&[surface(Chain::collect(vec![Flat]))]);
    let stateful = hash_commands(&[surface(Chain::collect(vec![Stateful {
        value: Rc::clone(&value),
    }]))]);
    assert_ne!(flat, stateful, "two programs shared one key");
}

/// The hole a structural key cannot close on its own: state behind a retained allocation.
#[test]
fn a_changed_value_behind_a_retained_chain_changes_the_key() {
    let value = Rc::new(Cell::new(7));
    let chain = Chain::collect(vec![Stateful {
        value: Rc::clone(&value),
    }]);
    let before = hash_commands(&[surface(chain.clone())]);

    // The chain is untouched — same `Arc`, same program — and only the value it reads moved.
    value.set(9);
    let after = hash_commands(&[surface(chain)]);

    assert_ne!(
        before, after,
        "a retained chain replayed its old uniforms over a changed value"
    );
}

/// A pass that declares no revision is claiming its uniforms are a function of the geo alone, so the
/// same chain keeps its key across frames — the reuse the structural key exists for.
#[test]
fn a_pure_pass_keeps_its_key_across_frames() {
    let chain = Chain::collect(vec![Flat]);
    assert_eq!(
        hash_commands(&[surface(chain.clone())]),
        hash_commands(&[surface(chain)]),
        "a stateless pass re-keyed itself"
    );
}
