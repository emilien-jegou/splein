// Responsibility: Regression tests for source traversal across filesystem links.

#[cfg(unix)]
#[test]
fn directory_symlinks_are_not_followed_during_source_discovery() {
    use super::rust_files;
    use crate::Config;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-walk-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "fn main() {}\n").unwrap();
    std::os::unix::fs::symlink(&root, root.join("src/back")).unwrap();
    let mut config = Config::default();
    config.roots = vec![PathBuf::from("src").to_string_lossy().into_owned()];

    assert_eq!(rust_files(&root, &config).len(), 1);

    std::fs::remove_dir_all(root).unwrap();
}
