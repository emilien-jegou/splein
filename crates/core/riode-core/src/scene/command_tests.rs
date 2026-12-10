// Responsibility: Probes for paint-chain cache identity — an equivalent chain must reuse, and a changed value must not.

use super::*;
use super::super::super::foundation::{Chain, Geo, LayerPaint, Pass};
use std::cell::Cell;
use std::rc::Rc;

/// A body a `Stateful` pass compiles; a compile-time static, so its address is stable.
const STATEFUL_BODY: &str = "fn stateful() -> vec4f { return vec4f(1.0); }";

/// A pass whose uniform comes from its own field — the ordinary case, and the one that makes an
/// allocation its payload's owner.
struct Flat {
    value: f32,
}

impl Flat {
    fn new(value: f32) -> Self {
        Self { value }
    }
}

impl Pass for Flat {
    fn body(&self) -> &'static str {
        "fn flat() -> vec4f { return vec4f(0.5); }"
    }
    fn param_lanes(&self) -> usize {
        1
    }
    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = self.value;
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

/// A rebuilt chain carries a different payload allocation, so it keys differently.
///
/// Not the outcome a cache wants, and it is the truthful one: a pass's identity includes the
/// uniforms it streams, and nothing in the tree can hash those for it yet. Hashing the program
/// descriptor alone made `Fill::solid(red)` and `Fill::solid(blue)` one key — a retained layer then
/// served the old colour. A miss costs a re-encode; the collision costs pixels.
#[test]
fn a_rebuilt_chain_keys_differently_until_its_pass_declares_its_payload() {
    let first = hash_commands(&[surface(Chain::collect(vec![Flat::new(0.5)]))]);
    let second = hash_commands(&[surface(Chain::collect(vec![Flat::new(0.5)]))]);
    assert_ne!(
        first, second,
        "two payloads shared one key; only a pass that declares its own identity may do that"
    );
}

/// What the chain *is* still decides the key: a different program is different paint.
#[test]
fn a_different_program_is_a_different_key() {
    let value = Rc::new(Cell::new(7));
    let flat = hash_commands(&[surface(Chain::collect(vec![Flat::new(0.5)]))]);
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

/// The same chain, hashed twice, is one key: the entry is stable for as long as the allocation is.
#[test]
fn the_same_chain_keeps_its_key_across_frames() {
    let chain = Chain::collect(vec![Flat::new(0.5)]);
    assert_eq!(
        hash_commands(&[surface(chain.clone())]),
        hash_commands(&[surface(chain)]),
        "an unchanged chain re-keyed itself, so nothing could ever be reused"
    );
}
