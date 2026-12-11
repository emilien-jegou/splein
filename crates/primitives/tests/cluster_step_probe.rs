// Responsibility: The cluster-interior caret policy, probed over a synthetic cluster table so the
// rule is testable without a face that ligates.

//! T04's remaining question was never the mechanism — the caret is anchored to the shaper's clusters
//! and a tripwire fails the day a face ligates — it was what the caret should do *inside* one cluster,
//! and the item asked for that to be "chosen from a rendered frame". A frame cannot be had here: no
//! face in this repository ligates. The policy is a pure function of (edges, previous caret,
//! direction), so it can be decided and pinned now, and the face-dependent half stays the tripwire.
//!
//! The rule: **nearer edge of travel**. Forward from inside a cluster lands on its end, backward on
//! its start. The table below is what a ligating face reports for `"fi"` — two graphemes, one cluster —
//! which is exactly the disagreement the item is about.

use riode_primitives::text::selection::cluster_step;

/// The clusters a ligating face reports for `"office"`: `ffi` shapes as one cluster, so the edges skip
/// the two grapheme boundaries inside it. A non-ligating face reports `0,1,2,3,4,5,6`.
const LIGATED: [usize; 5] = [0, 1, 3, 6, 6];

#[test]
fn stepping_from_an_edge_lands_on_the_neighbouring_edge() {
    assert_eq!(cluster_step(&LIGATED, 0, 1), 1, "forward from the start");
    assert_eq!(cluster_step(&LIGATED, 1, 1), 3, "forward lands past the ligature");
    assert_eq!(cluster_step(&LIGATED, 3, -1), 1, "back lands before it");
    assert_eq!(cluster_step(&LIGATED, 0, -1), 0, "a step off the start stays put");
}

/// The policy the item was missing: inside a cluster, the caret takes the nearer edge *of travel*, so a
/// forward step and a backward step from the same offset leave in different directions instead of
/// snapping back to where they came from.
#[test]
fn a_step_from_inside_a_cluster_follows_the_direction_of_travel() {
    // Offset 2 is the second `f` inside the `ffi` cluster, which spans 1..=3.
    assert_eq!(cluster_step(&LIGATED, 2, 1), 3, "forward leaves by the cluster's end");
    assert_eq!(cluster_step(&LIGATED, 2, -1), 1, "backward leaves by its start");
    assert_ne!(
        cluster_step(&LIGATED, 2, 1),
        cluster_step(&LIGATED, 2, -1),
        "the direction of travel is what decides the edge inside a cluster"
    );
}

/// A non-ligating face reports every grapheme, so stepping is the grapheme walk it always was — the
/// policy cannot change behaviour for the faces this repository ships.
#[test]
fn a_face_that_does_not_ligate_steps_one_grapheme() {
    let plain: [usize; 7] = [0, 1, 2, 3, 4, 5, 6];
    assert_eq!(cluster_step(&plain, 2, 1), 3);
    assert_eq!(cluster_step(&plain, 2, -1), 1);
    // Every edge but the last has a neighbour to step to.
    for offset in 0..plain.len() - 1 {
        let stepped = cluster_step(&plain, offset, 1);
        assert!(
            stepped == offset + 1,
            "offset {offset} stepped to {stepped}, not one grapheme forward"
        );
    }
}

/// Degenerate tables answer instead of panicking: an empty edge list is the only case a caller can hit
/// while a run is being reshaped.
#[test]
fn no_edges_is_no_movement() {
    assert_eq!(cluster_step(&[], 4, 1), 0);
    assert_eq!(cluster_step(&[], 4, -1), 0);
}
