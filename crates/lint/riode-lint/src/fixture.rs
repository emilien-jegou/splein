// Responsibility: The throwaway workspace a practice rule is tested against — files on disk, and
// the findings the inspector returns for them.

use super::inspect;
use crate::Config;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A throwaway workspace root holding `(relative path, contents)` files.
pub(crate) struct Fixture {
    root: PathBuf,
}

impl Fixture {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "riode-lint-practices-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        for (relative, contents) in files {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        Self { root }
    }

    pub(crate) fn findings(&self) -> Vec<(String, String)> {
        let mut config = Config::default();
        config.roots = vec!["crates".to_string()];
        inspect(&self.root, &config).into_iter().collect()
    }

    pub(crate) fn checks(&self) -> Vec<String> {
        self.findings()
            .into_iter()
            .map(|(check, _)| check)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}
