// Responsibility: Regression tests for project lint-policy loading and fallback.

use super::load;
use crate::Config;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_root() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "riode-lint-config-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn malformed_default_policy_is_not_treated_as_missing() {
    let root = temp_root();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("policy.ron"), "not valid RON").unwrap();

    assert!(load(&root, "policy.ron", "policy.ron", Config::default()).is_err());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_default_policy_uses_the_base_policy() {
    let root = temp_root();
    std::fs::create_dir_all(&root).unwrap();

    assert!(load(&root, "policy.ron", "policy.ron", Config::default()).is_ok());

    std::fs::remove_dir_all(root).unwrap();
}
