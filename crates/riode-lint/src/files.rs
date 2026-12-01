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
    fs::read_to_string(path)
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default()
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
