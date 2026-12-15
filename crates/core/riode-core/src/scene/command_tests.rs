// Responsibility: Probes for paint-chain cache identity — an equivalent chain must reuse, and a changed value must not.

use super::super::super::foundation::{Boundary, Chain, Geo, LayerPaint, Mask, Pass};
use super::*;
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
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build()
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

/// The same surface, with the bundle's landing fields edited.
fn surface_with(chain: &Chain, edit: impl FnOnce(&mut LayerPaint)) -> SceneCommand {
    let mut paint = LayerPaint {
        underlay: Some(chain.clone()),
        ..LayerPaint::default()
    };
    edit(&mut paint);
    SceneCommand::DrawSurface {
        rect: rect(),
        extent: rect(),
        paint,
    }
}

/// A bundle's landing fields are part of its identity, and they used to be invisible to the key.
///
/// The five chains answer *what* is painted; `resolution`, `boundary` and `mask` answer *how it
/// lands*, and the content hash stopped at the chains. Two chunks that differed only in a
/// `#[props]`-declared resolution, in the policy a read outside the capture takes, or in a
/// coverage mask hashed to one key — so the chunk cache replayed the first encode, at the first
/// target size, with the first read policy, over pixels the second one asked for.
#[test]
fn a_bundles_landing_fields_are_part_of_its_key() {
    let chain = Chain::collect(vec![Flat::new(0.5)]);
    let base = hash_commands(&[surface(chain.clone())]);

    let scaled = hash_commands(&[surface_with(&chain, |paint| paint.resolution = 2.0)]);
    let unclamped = hash_commands(&[surface_with(&chain, |paint| {
        paint.boundary = Boundary::Transparent;
    })]);
    let masked = hash_commands(&[surface_with(&chain, |paint| {
        paint.mask = Some(Mask::new(Flat::new(0.25)));
    })]);

    assert_ne!(base, scaled, "a layer at 2x reused the encode built for 1x");
    assert_ne!(base, unclamped, "a transparent read reused the clamped one");
    assert_ne!(base, masked, "an uncovered bundle reused the encode");
    assert_ne!(
        scaled, unclamped,
        "two landing differences collapsed into one key"
    );
}

/// What a mask's stages *are* decides the key too: same count, different program.
#[test]
fn a_mask_stage_s_program_is_part_of_its_key() {
    let chain = Chain::collect(vec![Flat::new(0.5)]);
    let flat = hash_commands(&[surface_with(&chain, |paint| {
        paint.mask = Some(Mask::new(Flat::new(0.25)));
    })]);
    let stateful = hash_commands(&[surface_with(&chain, |paint| {
        paint.mask = Some(Mask::new(Stateful {
            value: Rc::new(Cell::new(3)),
        }));
    })]);
    assert_ne!(flat, stateful, "two mask programs shared one key");
}

/// A mask that combines differently is different coverage, so it is a different key.
#[test]
fn a_mask_op_is_part_of_its_key() {
    let chain = Chain::collect(vec![Flat::new(0.5)]);
    let union = hash_commands(&[surface_with(&chain, |paint| {
        paint.mask = Some(Mask::new(Flat::new(0.25)).union(Flat::new(0.5)));
    })]);
    let intersect = hash_commands(&[surface_with(&chain, |paint| {
        paint.mask = Some(Mask::new(Flat::new(0.25)).intersect(Flat::new(0.5)));
    })]);
    assert_ne!(union, intersect, "two coverage combinations shared one key");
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
