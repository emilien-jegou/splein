// Responsibility: Regression tests for the backend-vocabulary rule — what counts as naming a
// rasterizer, and what is only a module explaining where its pixels go.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::neutrals::inspect;
use crate::Config;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A throwaway workspace with one neutral root.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "riode-lint-neutrals-{}-{}",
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

    fn findings(&self) -> Vec<(String, String)> {
        let mut config = Config::default();
        config.roots = vec!["crates".to_string()];
        config.neutral_roots = vec!["crates/core/src/scene".to_string()];
        inspect(&self.root, &config).into_iter().collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

/// The contract is about what the module can reach, so a type name is a finding.
#[test]
fn a_backend_type_in_a_neutral_module_is_reported() {
    let fixture = Fixture::new(&[(
        "crates/core/src/scene/render.rs",
        "pub(crate) fn upload(device: &wgpu::Device) {}\n",
    )]);

    assert_eq!(
        fixture.findings(),
        vec![(
            "backend-vocabulary".to_string(),
            "crates/core/src/scene/render.rs:1".to_string()
        )]
    );
}

/// A doc comment saying what a backend does with the output is the module telling the reader where
/// the pixels go, which is not the module knowing a backend. Only code is scanned.
#[test]
fn a_comment_naming_a_backend_is_not_a_finding() {
    let fixture = Fixture::new(&[(
        "crates/core/src/scene/mod.rs",
        "//! Backends replay these chunks: `riode-wgpu` meets the swapchain here.\n/// The wgpu sink reads it.\npub struct Scene;\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// The rule is scoped to the configured roots: a backend crate is full of these words on purpose.
#[test]
fn a_path_outside_the_neutral_roots_is_not_scanned() {
    let fixture = Fixture::new(&[(
        "crates/engine/src/context.rs",
        "pub(crate) fn upload(device: &wgpu::Device) {}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// The four words with an honest second life are deliberately absent from the list: an input
/// device, a uniform value and a device pixel ratio are not rasterizer vocabulary, and a rule that
/// named them would be muted within a week.
#[test]
fn words_with_a_second_life_are_not_vocabulary() {
    let fixture = Fixture::new(&[(
        "crates/core/src/scene/input.rs",
        "fn uniform(value: f32) -> f32 { value }\nfn device_scale(dpr: f32) -> f32 { dpr }\n",
    )]);

    assert!(fixture.findings().is_empty());
}

/// A word is matched whole: `shader` is a finding, `shaderless` is another name.
#[test]
fn a_word_is_matched_whole() {
    let fixture = Fixture::new(&[(
        "crates/core/src/scene/words.rs",
        "struct Shaderless;\nstruct Shader;\n",
    )]);

    assert_eq!(fixture.findings().len(), 1);
}

/// One finding per file, at its first offending line: the edit is the same at every site, and the
/// gate's output has to stay short enough to read.
#[test]
fn one_finding_per_file_at_its_first_line() {
    let fixture = Fixture::new(&[(
        "crates/core/src/scene/two.rs",
        "pub struct Fine;\npub struct A(wgpu::Device);\npub struct B(wgpu::Queue);\n",
    )]);

    assert_eq!(
        fixture.findings(),
        vec![(
            "backend-vocabulary".to_string(),
            "crates/core/src/scene/two.rs:2".to_string()
        )]
    );
}
