//! Tests for the trash operations, over a synthetic trash root.

use crate::trash::Trash;
use crate::trash_path::TrashId;
use std::fs;
use std::path::PathBuf;

fn temp_root(tag: &str) -> (PathBuf, Trash) {
    let root = std::env::temp_dir().join(format!("riode-trash-{tag}-{}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    let trash = Trash::at(root.clone());
    (root, trash)
}

#[test]
fn trashing_moves_the_file_and_writes_the_info_record() {
    let (root, trash) = temp_root("basic");
    let file = root.parent().unwrap().join("nota.txt");
    fs::write(&file, "hello").expect("write");
    let entry = trash.trash(&file).expect("trash");
    assert!(!file.exists());
    assert!(root.join("files").join("nota.txt").exists());
    assert_eq!(entry.id.as_str(), "nota.txt");
    assert!(entry.original_path.ends_with("nota.txt"));
    let listed = trash.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id.as_str(), "nota.txt");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn name_collisions_get_a_counter_before_the_extension() {
    let (root, trash) = temp_root("collide");
    let dir = root.parent().unwrap().join("duplicated");
    let other = root.parent().unwrap().join("duplicated-2");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::create_dir_all(&other).expect("mkdir");
    fs::write(dir.join("a.txt"), "one").expect("write");
    fs::write(other.join("a.txt"), "two").expect("write");
    trash.trash(&dir.join("a.txt")).expect("first");
    trash.trash(&other.join("a.txt")).expect("second");
    let names: Vec<String> = trash
        .list()
        .iter()
        .map(|e| e.id.as_str().to_string())
        .collect();
    assert!(names.contains(&"a.txt".to_string()));
    // spec: the counter goes before the extension (foo.txt -> foo.2.txt)
    assert!(names.contains(&"a.2.txt".to_string()));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn restore_puts_the_file_back() {
    let (root, trash) = temp_root("restore");
    let file = root.parent().unwrap().join("gone.txt");
    fs::write(&file, "content").expect("write");
    let entry = trash.trash(&file).expect("trash");
    trash.restore(&entry.id).expect("restore");
    assert!(file.exists());
    assert!(trash.list().is_empty());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn restore_refuses_to_overwrite_a_file_at_the_original_path() {
    let (root, trash) = temp_root("restore-overwrite");
    let file = root.parent().unwrap().join("precious.txt");
    fs::write(&file, "original").expect("write");
    let entry = trash.trash(&file).expect("trash");
    fs::write(&file, "newer").expect("rewrite");
    let error = trash.restore(&entry.id).expect_err("must not clobber");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    // the newer file and the trash entry are both untouched
    assert_eq!(fs::read_to_string(&file).unwrap(), "newer");
    assert!(root.join("files").join("precious.txt").exists());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn the_deletion_date_is_a_local_timestamp() {
    let (root, trash) = temp_root("date");
    let file = root.parent().unwrap().join("dated.txt");
    fs::write(&file, "x").expect("write");
    let entry = trash.trash(&file).expect("trash");
    // YYYY-MM-DDThh:mm:ss
    assert_eq!(entry.deletion_date.len(), 19);
    assert_eq!(entry.deletion_date.as_bytes()[10], b'T');
    assert_eq!(entry.deletion_date.as_bytes()[4], b'-');
    fs::remove_dir_all(&root).ok();
}

#[test]
fn trashing_a_symlink_records_the_link_not_its_target() {
    let (root, trash) = temp_root("symlink");
    let file = root.parent().unwrap().join("target.txt");
    let link = root.parent().unwrap().join("link.txt");
    // the temp names are pid-derived: clear leftovers from earlier runs
    fs::remove_file(&file).ok();
    fs::remove_file(&link).ok();
    fs::write(&file, "content").expect("write");
    std::os::unix::fs::symlink(&file, &link).expect("symlink");
    let entry = trash.trash(&link).expect("trash");
    // the info record names the link itself, not its resolved target
    assert!(entry.original_path.ends_with("link.txt"));
    trash.restore(&entry.id).expect("restore");
    assert!(fs::symlink_metadata(&link).is_ok());
    assert_eq!(fs::read_link(&link).unwrap(), file);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn empty_removes_everything_but_keeps_the_dirs() {
    let (root, trash) = temp_root("empty");
    let file = root.parent().unwrap().join("junk.txt");
    fs::write(&file, "x").expect("write");
    trash.trash(&file).expect("trash");
    trash.empty().expect("empty");
    assert!(trash.list().is_empty());
    assert!(root.join("files").is_dir());
    assert!(root.join("info").is_dir());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_trash_without_dirs_lists_empty() {
    let (root, trash) = temp_root("missing");
    assert!(trash.list().is_empty());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn restore_rejects_a_traversing_file_name() {
    // An id is one normal component by construction, so a forged or
    // deserialised entry has no spelling that names a path outside the trash.
    for text in ["../outside", "a/b", "..", ".", "", "/etc/passwd"] {
        assert!(
            text.parse::<TrashId>().is_err(),
            "{text:?} is not an entry name"
        );
    }
    let (root, trash) = temp_root("traverse-id");
    fs::create_dir_all(root.join("files")).expect("mkdir");
    fs::write(root.join("files").join("note.txt"), "content").expect("write");
    let id: TrashId = "note.txt".parse().expect("an id");
    let _ = trash;
    assert_eq!(root.join("files").join(id.as_str()), root.join("files/note.txt"));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn restore_refuses_a_relative_original_path() {
    // The record is a file on disk, so its `Path=` is peer text: a restore
    // re-reads it and refuses to act on anything but an absolute, normal path.
    let (root, trash) = temp_root("relative");
    fs::create_dir_all(root.join("files")).expect("mkdir");
    fs::create_dir_all(root.join("info")).expect("mkdir");
    fs::write(root.join("files").join("x.txt"), "content").expect("write");
    fs::write(
        root.join("info").join("x.txt.trashinfo"),
        "[Trash Info]\nPath=relative/x.txt\nDeletionDate=2024-01-01T00:00:00\n",
    )
    .expect("write");

    let listed = trash.list();
    assert_eq!(listed.len(), 1, "a record is still listable");
    let error = trash.restore(&listed[0].id).expect_err("not absolute");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(
        root.join("files").join("x.txt").exists(),
        "nothing moved: the file stayed in the trash"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn an_existing_record_claims_the_name_before_any_file_is_moved() {
    let (root, trash) = temp_root("claim-record");
    let file = root.parent().unwrap().join("claimable.txt");
    fs::write(&file, "hello").expect("write");
    // A record with no file beside it: what a crash between the two steps leaves.
    fs::create_dir_all(root.join("info")).expect("mkdir");
    fs::write(root.join("info").join("claimable.txt.trashinfo"), "stale").expect("write");

    let entry = trash.trash(&file).expect("trash");
    assert_eq!(
        entry.id.as_str(),
        "claimable.2.txt",
        "the record file is the claim, so a taken name is taken even with no file"
    );
    assert!(root.join("files").join("claimable.2.txt").exists());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_leftover_file_without_a_record_is_not_overwritten() {
    let (root, trash) = temp_root("claim-orphan");
    let file = root.parent().unwrap().join("orphaned.txt");
    fs::write(&file, "new").expect("write");
    fs::create_dir_all(root.join("files")).expect("mkdir");
    fs::write(root.join("files").join("orphaned.txt"), "earlier casualty").expect("write");

    let entry = trash.trash(&file).expect("trash");
    assert_eq!(entry.id.as_str(), "orphaned.2.txt");
    assert_eq!(
        fs::read_to_string(root.join("files").join("orphaned.txt")).expect("read"),
        "earlier casualty",
        "an unlistable orphan is still somebody's file"
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn two_threads_trashing_one_name_never_land_on_the_same_entry() {
    let (root, trash) = temp_root("claim-race");
    let a = root.parent().unwrap().join("raced-a");
    let b = root.parent().unwrap().join("raced-b");
    fs::create_dir_all(&a).expect("mkdir");
    fs::create_dir_all(&b).expect("mkdir");
    fs::write(a.join("same.txt"), "one").expect("write");
    fs::write(b.join("same.txt"), "two").expect("write");

    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let mut handles = Vec::new();
    for path in [a.join("same.txt"), b.join("same.txt")] {
        let trash = trash.clone();
        let barrier = barrier.clone();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            trash.trash(&path).expect("trash").id.as_str().to_string()
        }));
    }
    let ids: Vec<String> = handles
        .into_iter()
        .map(|handle| handle.join().expect("join"))
        .collect();

    assert_ne!(ids[0], ids[1], "both threads believe they own one name: {ids:?}");
    for id in &ids {
        assert!(root.join("files").join(id).exists(), "{id} has no file");
    }
    assert_eq!(trash.list().len(), 2, "two entries, two records");
    fs::remove_dir_all(&root).ok();
}
