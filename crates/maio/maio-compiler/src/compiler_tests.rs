// Responsibility: Regression tests for compiler cache reporting and output freshness.

use super::{Compiler, ProcessedOutput, ProcessorError, ProcessorRegistry, TaskProcessor};
use maio_core::{AssetSource, AssetTask, TaskSpec, MAIO_VERSION};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(serde::Serialize, serde::Deserialize)]
struct TestSpec;

impl TaskSpec for TestSpec {
    const KIND: &'static str = "freshness-test";
}

struct TestProcessor;

impl TaskProcessor for TestProcessor {
    fn process(
        &self,
        _task: &AssetTask,
        source_bytes: &[u8],
    ) -> Result<ProcessedOutput, ProcessorError> {
        Ok(ProcessedOutput {
            width: 1,
            height: 1,
            payload: vec![source_bytes[0]; 4],
        })
    }
}

fn temp_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "maio-compiler-freshness-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn cache_hits_are_reported_as_fresh() {
    let root = temp_dir();
    let output = root.join("artifacts");
    std::fs::create_dir_all(&root).unwrap();
    let task = AssetTask::new(
        AssetSource::Inline(vec![9]),
        &TestSpec,
        None,
    )
    .unwrap();
    let id = task.compute_id(MAIO_VERSION);
    let tasks = [(id, task)];
    let mut registry = ProcessorRegistry::new();
    registry.register(TestSpec::KIND, TestProcessor);
    let compiler = Compiler::new(root.clone(), output, registry);

    let first = compiler.compile(&tasks);
    assert!(first.fresh.is_empty());
    let second = compiler.compile(&tasks);
    assert_eq!(second.fresh, vec![id]);

    std::fs::remove_dir_all(root).unwrap();
}
