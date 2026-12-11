// Responsibility: Regression tests for the panic-site rule — what counts as a site,
// what an allow-list exempts, and what the policy must ignore.

use super::inspect;
use crate::Config;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A throwaway workspace root holding `(relative path, contents)` files.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "riode-lint-panics-{}-{}",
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

    /// Every reported site, as `file:line`, under the given allow-list.
    fn sites(&self, panic_allow: &[&str]) -> Vec<String> {
        let mut config = Config::default();
        config.roots = vec!["crates".to_string()];
        config.skip_dirs = vec!["target".to_string()];
        config.panic_allow = panic_allow.iter().map(|entry| entry.to_string()).collect();
        inspect(&self.root, &config)
            .into_iter()
            .map(|(_, file)| file)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

#[test]
fn a_panic_in_shipped_code_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn f() {\n    panic!(\"boom\");\n}\n",
    )]);
    assert_eq!(
        fixture.sites(&[]),
        vec!["crates/app/src/lib.rs:2".to_string()],
        "the site names file and line"
    );
}

#[test]
fn comments_that_mention_a_panic_are_not_sites() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "// panic!() in a comment is documentation\n/// `unreachable!()` too\n/* panic! block */\nfn f() {}\n",
    )]);
    assert!(fixture.sites(&[]).is_empty(), "{:?}", fixture.sites(&[]));
}

#[test]
fn a_cfg_test_module_is_not_shipped_code() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn f() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        panic!(\"only in a test\");\n    }\n}\n",
    )]);
    assert!(fixture.sites(&[]).is_empty(), "{:?}", fixture.sites(&[]));
}

#[test]
fn test_bench_and_example_paths_are_skipped() {
    let fixture = Fixture::new(&[
        ("crates/app/tests/probe.rs", "fn t() { panic!(\"x\"); }\n"),
        (
            "crates/app/src/thing_tests.rs",
            "fn t() { panic!(\"x\"); }\n",
        ),
        ("crates/app/examples/demo.rs", "fn t() { panic!(\"x\"); }\n"),
    ]);
    assert!(fixture.sites(&[]).is_empty(), "{:?}", fixture.sites(&[]));
}

#[test]
fn an_allow_listed_prefix_is_exempt() {
    let fixture = Fixture::new(&[
        (
            "crates/app/src/parsers/sizing.rs",
            "fn f() { panic!(\"authoring typo\"); }\n",
        ),
        (
            "crates/app/src/other.rs",
            "fn f() { unreachable!(\"not exempt\"); }\n",
        ),
    ]);
    assert_eq!(
        fixture.sites(&["crates/app/src/parsers/"]),
        vec!["crates/app/src/other.rs:1".to_string()],
        "the prefix exempts the parser only"
    );
}

#[test]
fn every_panic_family_macro_counts() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn f() {\n    panic!(\"a\");\n    unreachable!(\"b\");\n    todo!(\"c\");\n    unimplemented!(\"d\");\n}\n",
    )]);
    assert_eq!(
        fixture.sites(&[]),
        vec![
            "crates/app/src/lib.rs:2".to_string(),
            "crates/app/src/lib.rs:3".to_string(),
            "crates/app/src/lib.rs:4".to_string(),
            "crates/app/src/lib.rs:5".to_string(),
        ]
    );
}

#[test]
fn code_outside_the_crates_root_is_out_of_scope() {
    let fixture = Fixture::new(&[
        ("crates/app/src/lib.rs", "fn f() {}\n"),
        (
            "examples/demo/src/main.rs",
            "fn main() { panic!(\"demo\"); }\n",
        ),
    ]);
    assert!(
        fixture.sites(&[]).is_empty(),
        "an example's panic is the developer's own terminal"
    );
}
