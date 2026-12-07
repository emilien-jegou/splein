// Responsibility: Pins the identity rules an asset id must obey across builds and edits.

use maio_core::{AssetSource, AssetTask, TaskSpec};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Spec {
    width: u32,
}

impl TaskSpec for Spec {
    const KIND: &'static str = "test:rasterize";
}

#[derive(Serialize, Deserialize)]
struct OtherSpec {
    width: u32,
}

impl TaskSpec for OtherSpec {
    const KIND: &'static str = "test:rasterize";
    const VERSION: u32 = 2;
}

fn path_task(path: &str, content: [u8; 16], width: u32) -> AssetTask {
    AssetTask::new(
        AssetSource::Path {
            path: path.into(),
            content_hash: content,
        },
        &Spec { width },
        Some("test".into()),
    )
    .expect("encode")
}

#[test]
fn editing_a_file_keeps_the_id() {
    let before = path_task("assets/logo.png", [1; 16], 64);
    let after = path_task("assets/logo.png", [2; 16], 64);
    assert_eq!(
        before.id(),
        after.id(),
        "source content must not move an asset's identity; freshness is the header's job"
    );
}

#[test]
fn different_paths_do_not_collide() {
    let a = path_task("assets/a.png", [1; 16], 64);
    let b = path_task("assets/b.png", [1; 16], 64);
    assert_ne!(a.id(), b.id());
}

/// Two spellings of one file are two identities, on purpose: the store keys on
/// the name the code wrote, so registration never asks the filesystem what a name
/// means — no `stat`, no symlink resolution. The cost is a duplicate bake, not a
/// wrong artifact; canonicalizing instead would make an id depend on where the
/// tree sits.
#[test]
fn a_second_spelling_of_one_file_is_a_second_identity() {
    let plain = path_task("assets/logo.png", [1; 16], 64);
    let dotted = path_task("./assets/logo.png", [1; 16], 64);
    assert_ne!(plain.id(), dotted.id());
}

#[test]
fn parameters_are_part_of_the_identity() {
    let small = path_task("assets/logo.png", [1; 16], 64);
    let large = path_task("assets/logo.png", [1; 16], 128);
    assert_ne!(small.id(), large.id());
}

#[test]
fn spec_revision_invalidates_the_id() {
    let v1 = path_task("assets/logo.png", [1; 16], 64);
    let source = AssetSource::Path {
        path: "assets/logo.png".into(),
        content_hash: [1; 16],
    };
    let v2 = AssetTask::new(source, &OtherSpec { width: 64 }, None).expect("encode");
    assert_ne!(v1.id(), v2.id());
}

#[test]
fn the_identity_composition_is_pinned() {
    // Pinned against an explicit engine version rather than `MAIO_VERSION`, so
    // a version bump does not fail this test: what it guards is the composition
    // (scheme, kind, spec revision, source name, payload), not the crate tag.
    // If this value changes, every id ever journaled changes with it.
    let task = path_task("assets/logo.png", [0; 16], 64);
    assert_eq!(task.compute_id("maio-test-engine").as_hex(), PINNED);
}

const PINNED: &str = "615b0e85ecb98ecb60296d62244620b2";
