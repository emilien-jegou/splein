// Responsibility: Proves the bake journal's round trip — an `<img>` task compiled through
// `compile_and_commit` lands in `target/assets` and in the journal, and a fresh handle reads both back.

//! The gate `roadmap/crate.md` C11 asks for.
//!
//! `image_bake_probe.rs` proves the processor is registered and that it resizes; it deliberately
//! does not touch the journal. This probe is the other half: it drives the *real* path a build
//! takes — `Maiodb::register`, `compile_and_commit`, then read the artifact back from
//! `target/assets` — and then re-opens the journal from disk to check that what it recorded agrees
//! with the file.
//!
//! The shape it mirrors is the one the macro emits: `load_asset` is called with
//! `Path::new("target/assets")` relative to the workspace root, and a file named `<id>.bin` in
//! that directory is what it reads. A probe that invented its own layout would prove nothing.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use maio::Maiodb;
use maio_compiler::{compile_and_commit, Compiler, ProcessorRegistry};
use maio_core::{AssetSource, AssetTask, MAIO_VERSION};
use riode_primitives::image::{register_processors, ImageTask};

/// A solid red RGBA8 PNG of the given size, built here so the probe owns its bytes.
fn source_png(width: u32, height: u32) -> Vec<u8> {
    let mut buffer = image::RgbaImage::new(width, height);
    for pixel in buffer.pixels_mut() {
        *pixel = image::Rgba([255, 0, 0, 255]);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    buffer
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("an in-memory PNG encodes");
    out.into_inner()
}

/// A throwaway workspace: a `target/assets` output directory and a `target/.maio` journal, which is
/// exactly where `Maiodb::open_workspace` puts one.
fn workspace() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-image-journal-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join("target/assets")).expect("a workspace has a target dir");
    root
}

/// The artifact path `load_asset` computes for `id`: `<workspace>/target/assets/<hex>.bin`.
fn artifact_path(workspace: &Path, id: &maio_core::AssetId) -> PathBuf {
    workspace
        .join("target/assets")
        .join(format!("{}.bin", id.as_hex()))
}

#[test]
fn a_bake_lands_on_disk_and_in_the_journal_and_reads_back() {
    let root = workspace();
    let assets = root.join("target/assets");
    let db = Maiodb::open_workspace(&root).expect("the workspace journal opens");
    let task = AssetTask::new(
        AssetSource::Inline(source_png(8, 4)),
        &ImageTask {
            width: 2,
            height: 2,
        },
        None,
    )
    .expect("the spec postcards");
    let id = task.compute_id(MAIO_VERSION);
    db.register(&task).expect("the task is registered");

    let mut registry = ProcessorRegistry::new();
    register_processors(&mut registry);
    let compiler = Compiler::new(root.clone(), assets.clone(), registry);
    let report =
        compile_and_commit(&db, &compiler, &[(id, task.clone())]).expect("the commit succeeds");

    assert!(
        report.failed.is_empty(),
        "nothing failed to bake: {:?}",
        report.failed
    );
    assert_eq!(
        report.compiled.len(),
        1,
        "one task in, one artifact compiled"
    );

    // 1. The file `load_asset` will look for is there, and it decodes as the artifact the header
    //    claims: the size the task asked for, not the 8x4 source's.
    let path = artifact_path(&root, &id);
    assert!(
        path.is_file(),
        "the bake wrote {} — the name `load_asset` computes",
        path.display()
    );
    let baked = maio_compiler::load(&assets, &id).expect("the artifact re-reads");
    assert_eq!((baked.header.width, baked.header.height), (2, 2));
    assert_eq!(
        baked.pixels.len(),
        2 * 2 * 4,
        "premultiplied RGBA8: four bytes a pixel"
    );

    // 2. A *fresh* handle — a new process, in the dev loop — sees the same task as complete, and
    //    what it recorded about the artifact agrees with the bytes on disk.
    let replayed = Maiodb::open_workspace(&root)
        .expect("the journal reopens")
        .snapshot()
        .expect("the journal replays");
    let meta = replayed
        .artifacts
        .get(&id)
        .expect("the completed artifact is in the journal");
    assert_eq!(
        meta.size,
        std::fs::metadata(&path).expect("the artifact is a file").len(),
        "the journal's recorded size is the artifact's actual size"
    );
    assert!(
        replayed.pending().is_empty(),
        "a completed bake owes no re-bake: {:?}",
        replayed.pending()
    );

    // 3. Re-compiling is a cache hit, which is only true if the artifact written above carries the
    //    source and engine hashes the compiler derives now.
    let mut registry = ProcessorRegistry::new();
    register_processors(&mut registry);
    let again = Compiler::new(root.clone(), assets, registry).compile(&[(id, task)]);
    assert_eq!(again.fresh, vec![id], "the second pass finds it already baked");

    std::fs::remove_dir_all(&root).expect("the throwaway workspace is removed");
}
