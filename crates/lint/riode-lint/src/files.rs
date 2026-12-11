// Responsibility: Source-file discovery, relative paths, and code-line counting.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Config;

pub(crate) fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Fails when a configured root is missing or is not a directory.
///
/// Discovery treats an unreadable directory as empty, which is right for a
/// single subtree and catastrophic for a root: the gate would report "no policy
/// findings" and exit 0 while checking nothing. Every root must exist.
pub(crate) fn validate_roots(root: &Path, config: &Config) -> Result<(), String> {
    if config.roots.is_empty() {
        return Err("no `roots` configured: the policy would scan nothing".into());
    }
    for name in &config.roots {
        let dir = root.join(name);
        match fs::metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(format!("root `{name}` is not a directory: {}", dir.display())),
            Err(error) => {
                return Err(format!(
                    "root `{name}` cannot be read ({}): {error}",
                    dir.display()
                ))
            }
        }
    }
    Ok(())
}

pub(crate) fn rust_files(root: &Path, config: &Config) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for name in &config.roots {
        walk(&root.join(name), config, &mut out);
    }
    out
}

fn walk(dir: &Path, config: &Config, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let name = entry.file_name();
            if !config
                .skip_dirs
                .iter()
                .any(|skip| skip == &name.to_string_lossy())
            {
                walk(&path, config, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

pub(crate) fn lines(path: &Path) -> Vec<String> {
    // Lossy rather than `read_to_string`: a single latin-1 byte in a comment must
    // not turn the file into an empty one, which would silence every rule on it
    // (`panic-site` finds nothing, `responsibility` fires, `file-length` counts 0).
    let bytes = fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The line range of every `#[cfg(test)] mod … { }`, brace-matched.
pub(crate) fn cfg_test_regions(lines: &[String]) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].trim_start().starts_with("#[cfg(test)]") {
            index += 1;
            continue;
        }
        let start = index + 1;
        // The module may open on the attribute's own line or the next one.
        let mut depth = 0;
        let mut cursor = index;
        let mut opened = false;
        while cursor < lines.len() {
            depth += i32::try_from(lines[cursor].matches('{').count()).unwrap_or(i32::MAX);
            depth -= i32::try_from(lines[cursor].matches('}').count()).unwrap_or(i32::MAX);
            if depth > 0 {
                opened = true;
            }
            if opened && depth <= 0 {
                regions.push((start, cursor + 1));
                index = cursor;
                break;
            }
            cursor += 1;
        }
        if !opened {
            // A `#[cfg(test)]` that guides an item rather than opening a module.
            index += 1;
        } else if cursor >= lines.len() {
            regions.push((start, lines.len()));
            break;
        }
        index += 1;
    }
    regions
}

/// Test, bench and example sources: a rule about shipped code does not scan them.
///
/// A panic in a test is a failed test, and a best-practice warning in a fixture
/// is noise — both are the developer's own code, not the framework's contract.
pub(crate) fn is_test_path(relative: &str) -> bool {
    relative.contains("/tests/")
        || relative.contains("/benches/")
        || relative.contains("/examples/")
        || relative.ends_with("_tests.rs")
        || relative.ends_with("_probe.rs")
        || relative.ends_with("/tests.rs")
}

/// Code lines only: blank lines, `//` comments, and `///`/`//!` docs excluded.
pub(crate) fn code_lines(path: &Path) -> usize {
    let mut count = 0;
    let mut in_block = false;
    for line in lines(path) {
        let text = line.trim();
        if in_block {
            if text.contains("*/") {
                in_block = false;
            }
            continue;
        }
        if text.starts_with("/*") {
            in_block = !text.contains("*/");
            continue;
        }
        if !text.is_empty() && !text.starts_with("//") {
            count += 1;
        }
    }
    count
}
