// Responsibility: Proves the journal appends one record per call site and re-bakes only stale artifacts.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use maio::{ArtifactMeta, Maiodb};
use maio_core::{AssetSource, AssetTask, TaskSpec};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Spec {
    width: u32,
}

impl TaskSpec for Spec {
    const KIND: &'static str = "test:rasterize";
}

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

fn fresh_db() -> Maiodb {
    let dir = std::env::temp_dir().join(format!(
        "maio-store-test-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("temp dir");
    Maiodb::at_manifest(dir.join("manifest.maiodb"))
}

fn task(content: [u8; 16]) -> AssetTask {
    AssetTask::new(
        AssetSource::Path {
            path: PathBuf::from("assets/logo.png"),
            content_hash: content,
        },
        &Spec { width: 64 },
        Some("test".into()),
    )
    .expect("encode")
}

fn meta(content: [u8; 16]) -> ArtifactMeta {
    ArtifactMeta {
        source_hash: content,
        size: 16,
        completed_at_ms: 0,
    }
}

fn manifest_len(db: &Maiodb) -> u64 {
    std::fs::metadata(db.manifest_path())
        .expect("manifest exists")
        .len()
}

#[test]
fn re_expanding_an_unchanged_macro_appends_nothing() {
    let db = fresh_db();
    db.register(&task([1; 16])).expect("first register");
    let after_first = manifest_len(&db);
    db.register(&task([1; 16])).expect("second register");
    assert_eq!(
        manifest_len(&db),
        after_first,
        "an untouched call site must not grow the journal on every build"
    );
}

#[test]
fn an_edited_source_refreshes_the_same_task() {
    let db = fresh_db();
    let id = db.register(&task([1; 16])).expect("first register").id();
    let edited = db.register(&task([2; 16])).expect("register after edit").id();

    assert_eq!(id, edited, "an edit must not create a second asset");
    let snapshot = db.snapshot().expect("snapshot");
    assert_eq!(snapshot.tasks.len(), 1, "one task per call site");
    assert_eq!(
        snapshot.tasks[&id].source_content_hash(),
        Some([2; 16]),
        "the newest source bytes are what a bake will read"
    );
}

#[test]
fn pending_follows_source_freshness() {
    let db = fresh_db();
    let id = db.register(&task([1; 16])).expect("register").id();
    let after_register = db.snapshot().expect("snapshot");
    assert_eq!(after_register.pending().len(), 1);
    drop(after_register);

    db.complete(id, &meta([1; 16])).expect("complete");
    let after_bake = db.snapshot().expect("snapshot");
    assert!(
        after_bake.pending().is_empty(),
        "a bake of exactly these bytes is fresh"
    );
    drop(after_bake);

    db.register(&task([2; 16])).expect("register after edit");
    let after_edit = db.snapshot().expect("snapshot");
    let pending = after_edit.pending();
    assert_eq!(pending.len(), 1, "edited bytes owe a re-bake");
    assert_eq!(pending[0].0, id);
}

#[test]
fn an_acknowledgement_says_what_it_covers() {
    let db = fresh_db();
    let registered = db.register(&task([1; 16])).expect("register");
    assert_eq!(
        registered.ack().durability(),
        maio::Durability::Buffered,
        "the default mode must be the honest one, not the flattering one"
    );
    assert!(registered.ack().wrote());

    let again = db.register(&task([1; 16])).expect("re-register");
    assert!(
        !again.ack().wrote(),
        "an untouched call site appended nothing, so the earlier promise is the one that holds"
    );
}

#[test]
fn a_synced_store_says_so_on_every_write() {
    let db = fresh_db().with_durability(maio::Durability::Synced);
    let id = db.register(&task([1; 16])).expect("register").id();
    let ack = db.complete(id, &meta([1; 16])).expect("complete");
    assert_eq!(ack.durability(), maio::Durability::Synced);
    assert!(ack.wrote());
}
