// Responsibility: Performs filesystem mtime scans and computes pure source freshness decisions.

use std::path::Path;
use std::time::SystemTime;

/// Decision outcome for source freshness checks.
#[derive(Debug, PartialEq, Eq)]
pub enum FreshDecision {
    Build,
    Quiet,
}

/// Evaluates whether source mtime warrants triggering a build.
pub fn decide_freshness(
    max_src: SystemTime,
    last_trigger: Option<SystemTime>,
    loaded: Option<SystemTime>,
) -> (FreshDecision, Option<SystemTime>) {
    if loaded.is_some() && last_trigger.is_some_and(|t| max_src <= t) {
        return (FreshDecision::Quiet, last_trigger);
    }
    let baseline = Some(max_src);
    let stale = loaded.is_none_or(|loaded_at| max_src > loaded_at);
    let decision = if stale {
        FreshDecision::Build
    } else {
        FreshDecision::Quiet
    };
    (decision, baseline)
}

/// Finds the newest modification time under a directory recursively.
pub fn max_mtime_under(dir: &Path) -> Option<SystemTime> {
    let mut max = None;
    walk(dir, &mut max);
    max
}

fn walk(dir: &Path, max: &mut Option<SystemTime>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk(&path, max);
        } else if kind.is_file() {
            if let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) {
                *max = Some(max.map_or(mtime, |t: SystemTime| t.max(mtime)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_loaded_library_is_stale_when_sources_exist() {
        let source_time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);

        assert_eq!(
            decide_freshness(source_time, Some(source_time), None),
            (FreshDecision::Build, Some(source_time))
        );
    }
}
