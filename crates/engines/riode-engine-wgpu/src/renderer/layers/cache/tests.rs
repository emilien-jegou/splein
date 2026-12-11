// Responsibility: Proofs of the layer-content budget — bytes stop the store, not the entry count.

use super::*;

/// A key for the probe: the id is the layer, the ordinal fixes which of its layers.
fn key(id: u64) -> LayerKey {
    LayerKey {
        id: riode_core::scene::command::LayerId(id),
        ordinal: 0,
    }
}

/// The weight of a card-sized layer at density 1 (300×120, `INTERMEDIATE`).
fn card() -> u64 {
    texture_bytes(300, 120, crate::formats::INTERMEDIATE)
}

/// The weight of a viewport-sized layer at density 1 (1024×600, `INTERMEDIATE`).
fn viewport() -> u64 {
    texture_bytes(1024, 600, crate::formats::INTERMEDIATE)
}

/// `count` entries of `weight` bytes each, stamped in insertion order.
fn entries(count: usize, weight: u64) -> Vec<(LayerKey, u64, u64)> {
    (0..count as u64)
        .map(|id| (key(id), weight, id))
        .collect()
}

/// The count is the hard stop for a page of small layers, and it is the only thing that binds
/// there: sixty-four cards are 9 MB, well inside the byte budget, so a strict byte reading would
/// keep thousands of them.
#[test]
fn small_layers_stop_at_the_entry_cap_and_the_bytes_are_nowhere_near_it() {
    let sixty_four = entries(MAX_CACHED_LAYERS, card());
    assert!(
        (sixty_four.len() as u64) * card() < MAX_CACHED_LAYER_BYTES,
        "the premise: sixty-four cards fit the byte budget"
    );
    assert!(over_budget(&sixty_four, key(999)).is_empty(), "sixty-four cards are inside both ceilings");

    let mut sixty_five = sixty_four.clone();
    sixty_five.push((key(64), card(), 64));
    let victims = over_budget(&sixty_five, key(64));
    assert_eq!(victims, vec![key(0)], "the oldest entry goes, and only it");
}

/// The bytes are the budget. Sixty-four viewport-sized layers are ~150 MB — two and a half times
/// the ceiling — so the store has to drop entries the *count* still allows, and what it drops is
/// the least recently shown.
#[test]
fn large_layers_stop_at_the_byte_budget_before_the_count() {
    let mut all = entries(MAX_CACHED_LAYERS, viewport());
    all.push((key(64), viewport(), 64));
    assert!(
        (all.len() as u64) * viewport() > MAX_CACHED_LAYER_BYTES,
        "the premise: sixty-five viewports are over the budget"
    );

    let victims = over_budget(&all, key(64));
    let kept = all.len() - victims.len();
    assert!(kept < MAX_CACHED_LAYERS, "the count was not the ceiling that bound");
    assert_eq!(
        victims,
        (0..victims.len() as u64).map(key).collect::<Vec<_>>(),
        "eviction is in least-recently-shown order"
    );
    assert!(
        (kept as u64) * viewport() <= MAX_CACHED_LAYER_BYTES,
        "what survives has to fit the budget it was chosen for"
    );
}

/// The entry being stored is never its own victim, even when it is the oldest and the largest: a
/// frame that cached a layer and immediately evicted it would re-render every frame and miss every
/// frame, which is worse than not caching at all.
#[test]
fn the_entry_being_stored_survives_its_own_eviction() {
    let mut all = entries(4, viewport());
    all[0].2 = 0; // the oldest stamp, and the one being stored
    let keep = all[0].0;

    let victims = over_budget(&all, keep);
    assert!(!victims.contains(&keep), "the store evicted the entry it just wrote");
    // Four viewports are under the byte ceiling on their own, so nothing is dropped here either.
    assert!(victims.is_empty(), "a page inside the budget evicts nothing");

    // A single layer larger than the whole budget is still kept: the only thing to drop is itself.
    let huge = vec![(key(7), MAX_CACHED_LAYER_BYTES * 2, 3)];
    assert!(over_budget(&huge, key(7)).is_empty(), "an oversized layer is stored, not silently refused");
}
