// Responsibility: Checks module import boundaries, file headers, and code-line budgets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::repo;

const ROOTS: [&str; 4] = ["crates", "examples", "bench", "plugins"];
const SKIP_DIRS: [&str; 6] = ["target", "node_modules", "keep_dont_delete", "maio", "rstml", ".git"];
const MAX_CODE_LINES: usize = 250;

type Violation = (String, String);
type Violations = BTreeSet<Violation>;

pub(crate) fn check() -> u8 {
    let violations = collect();
    let baseline = read_baseline();
    let new: Vec<_> = violations.difference(&baseline).cloned().collect();
    let fixed: Vec<_> = baseline.difference(&violations).cloned().collect();
    print_counts("guardrails", &violations);
    if !fixed.is_empty() {
        println!("baseline entries now clean: {} (remove them)", fixed.len());
    }
    if new.is_empty() {
        println!("no new violations");
        return 0;
    }
    println!("new violations: {}", new.len());
    for (check, path) in new {
        println!("  {check}: {path}");
    }
    1
}

pub(crate) fn update() -> u8 {
    let violations = collect();
    write_baseline(&violations);
    print_counts("baseline updated", &violations);
    0
}

pub(crate) fn report() -> u8 {
    print_counts("guardrails", &collect());
    0
}

fn print_counts(label: &str, violations: &Violations) {
    let mut counts = BTreeMap::<&str, usize>::new();
    for (check, _) in violations {
        *counts.entry(check.as_str()).or_default() += 1;
    }
    println!("{label}: {counts:?}");
}

fn collect() -> Violations {
    let root = repo::root();
    let mut violations = Violations::new();
    for path in rust_files(&root) {
        let relative = repo::relative(&root, &path);
        inspect_module(&path, &relative, &mut violations);
        if code_lines(&path) > MAX_CODE_LINES {
            violations.insert(("file-length".into(), relative.clone()));
        }
        if !has_header(&path) {
            violations.insert(("responsibility".into(), relative));
        }
    }
    violations
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for name in ROOTS {
        walk(&root.join(name), &mut out);
    }
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if !SKIP_DIRS.contains(&name.to_string_lossy().as_ref()) {
                walk(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn inspect_module(path: &Path, relative: &str, violations: &mut Violations) {
    let Some((own, is_mod)) = module_context(relative) else {
        return;
    };
    if own.is_empty() {
        return;
    }
    if is_mod {
        if imports_outside_block(path) {
            violations.insert(("mod-imports".into(), relative.into()));
        }
        return;
    }
    let own_path = own.join("::");
    for line in lines(path) {
        if !is_crate_use(&line) {
            continue;
        }
        let rest = line.split("crate::").nth(1).unwrap_or("").trim();
        let internal = rest.starts_with(&format!("{own_path}::"))
            || rest.trim_end_matches(';') == own_path;
        let check = if internal { "internal-path" } else { "module-import" };
        violations.insert((check.into(), relative.into()));
        break;
    }
}

fn module_context(relative: &str) -> Option<(Vec<&str>, bool)> {
    let parts: Vec<&str> = relative.split('/').collect();
    let src = parts.iter().rposition(|part| *part == "src")?;
    let own = &parts[src + 1..parts.len() - 1];
    let is_mod = parts.last() == Some(&"mod.rs");
    Some((own.to_vec(), is_mod))
}

fn imports_outside_block(path: &Path) -> bool {
    let mut in_imports = false;
    let mut depth = 0i32;
    for line in lines(path) {
        if !in_imports && is_imports_module(&line) {
            in_imports = true;
            depth = brace_delta(&line);
            if depth <= 0 {
                in_imports = false;
            }
            continue;
        }
        if in_imports {
            depth += brace_delta(&line);
            if depth <= 0 {
                in_imports = false;
            }
            continue;
        }
        if is_crate_use(&line) {
            return true;
        }
    }
    false
}

fn is_imports_module(line: &str) -> bool {
    strip_visibility(line).starts_with("mod imports") && line.contains('{')
}

fn is_crate_use(line: &str) -> bool {
    strip_visibility(line).starts_with("use crate::")
}

fn strip_visibility(line: &str) -> &str {
    let trimmed = line.trim_start();
    let Some(rest) = trimmed.strip_prefix("pub") else {
        return trimmed;
    };
    let rest = rest.trim_start();
    if let Some(rest) = rest.strip_prefix('(') {
        return rest.find(')').map_or(rest, |end| rest[end + 1..].trim_start());
    }
    rest
}

fn brace_delta(line: &str) -> i32 {
    line.matches('{').count() as i32 - line.matches('}').count() as i32
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn code_lines(path: &Path) -> usize {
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

fn has_header(path: &Path) -> bool {
    for line in lines(path) {
        let text = line.trim();
        if text.is_empty() || text.starts_with("#![") {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        return text.starts_with("//!")
            || lower.starts_with("// responsibility")
            || lower.starts_with("// single responsibility");
    }
    false
}

fn baseline_path() -> PathBuf {
    repo::script("guardrails-baseline.txt")
}

fn read_baseline() -> Violations {
    let text = fs::read_to_string(baseline_path()).unwrap_or_default();
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .map(|(check, path)| (check.to_owned(), path.to_owned()))
        .collect()
}

fn write_baseline(violations: &Violations) {
    let mut text = String::from(
        "# Generated by `cargo xtask guardrails update`.\n\
         # Each entry is a known violation to burn down; new ones fail CI.\n",
    );
    for (check, path) in violations {
        text.push_str(&format!("{check}\t{path}\n"));
    }
    fs::write(baseline_path(), text).expect("write guardrails baseline");
}
