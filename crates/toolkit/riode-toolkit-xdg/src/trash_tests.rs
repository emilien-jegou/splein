//! Tests for the trash operations, over a synthetic trash root.

use crate::trash::Trash;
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
    assert_eq!(entry.file_name, "nota.txt");
    assert!(entry.original_path.ends_with("nota.txt"));
    let listed = trash.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].file_name, "nota.txt");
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
    let names: Vec<String> = trash.list().iter().map(|e| e.file_name.clone()).collect();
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
    trash.restore(&entry).expect("restore");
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
    let error = trash.restore(&entry).expect_err("must not clobber");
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
    trash.restore(&entry).expect("restore");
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
