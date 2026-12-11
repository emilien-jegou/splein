// Responsibility: Policy checks for module boundaries, headers, and code-line budgets.

use std::collections::BTreeMap;
use std::path::Path;

use crate::baseline::{self, Violations};
use crate::files;
use crate::practices::{self, PRACTICES};
use crate::Config;

pub(crate) fn check(root: &Path, config: &Config) -> u8 {
    let violations = collect(root, config);
    let practice_findings = practices::inspect(root, config);
    print_practices(&practice_findings);
    let baseline = baseline::read(&config.baseline_path(root));
    let mut new: Vec<_> = violations.difference(&baseline).cloned().collect();
    let fixed: Vec<_> = baseline.difference(&violations).cloned().collect();
    print_counts("riode-lint", &violations);
    // Practices warn; a crate that finished migrating can make them block.
    let denied: Vec<_> = practice_findings
        .iter()
        .filter(|(_, file)| config.denies_practice(file))
        .cloned()
        .collect();
    if !denied.is_empty() {
        println!("denied practices: {}", denied.len());
        new.extend(denied);
    }
    if !fixed.is_empty() {
        println!("baseline entries now clean: {} (remove them)", fixed.len());
    }
    if new.is_empty() {
        println!("no new violations");
        return 0;
    }
    println!("new violations: {}", new.len());
    for (check, file) in new {
        println!("  {check}: {file}");
    }
    1
}

pub(crate) fn update(root: &Path, config: &Config) -> u8 {
    let violations = collect(root, config);
    // Practices are not baselined: their count is the progress number, and an
    // accepted-then-recorded practice debt would read as solved.
    print_practices(&practices::inspect(root, config));
    if let Err(message) = baseline::write(&config.baseline_path(root), &violations) {
        eprintln!("riode-lint: {message}");
        return 2;
    }
    print_counts("baseline updated", &violations);
    0
}

pub(crate) fn report(root: &Path, config: &Config) -> u8 {
    print_counts("riode-lint", &collect(root, config));
    for (check, file) in practices::inspect(root, config) {
        let hint = hint(&check).unwrap_or_else(|| "preferred spelling".into());
        println!("  {file}: {hint}");
    }
    0
}

/// Prints one line per practice rule and how many sites it found.
///
/// Counts rather than sites: the gate's output has to stay short enough to
/// read, and the number is what a migration is measured by. `--report` lists
/// the sites with their hint.
fn print_practices(findings: &Violations) {
    if findings.is_empty() {
        return;
    }
    let counts = counts(findings);
    let parts: Vec<String> = counts
        .iter()
        .map(|(check, count)| {
            format!(
                "{count} {}",
                check.strip_prefix("practice:").unwrap_or(check.as_str())
            )
        })
        .collect();
    println!("riode-lint practices: {} (warnings)", parts.join(" · "));
}

/// The one-line hint a finding prints: what to write, and why.
pub(crate) fn hint(check: &str) -> Option<String> {
    let id = check.strip_prefix("practice:")?;
    let practice = PRACTICES.iter().find(|practice| practice.id == id)?;
    Some(format!("use {} — {}", practice.preferred, practice.why))
}

/// Rule id → how many sites it found, in id order.
pub(crate) fn counts(violations: &Violations) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for (check, _) in violations {
        *counts.entry(check.clone()).or_insert(0) += 1;
    }
    counts
}

fn print_counts(label: &str, violations: &Violations) {
    let mut counts = BTreeMap::<&str, usize>::new();
    for (check, _) in violations {
        *counts.entry(check.as_str()).or_default() += 1;
    }
    if counts.is_empty() {
        println!("{label}: no policy findings");
        return;
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|(check, count)| format!("{count} {check}"))
        .collect();
    println!("{label}: {}", parts.join(" · "));
}

fn collect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    violations.extend(crate::dependency::inspect(root, config));
    violations.extend(crate::layout::inspect(root, config));
    violations.extend(crate::ladder::inspect(root, config));
    violations.extend(crate::publish::inspect(root, config));
    violations.extend(crate::vocabulary::inspect(root, config));
    violations.extend(crate::manifest_features::inspect(root, config));
    violations.extend(crate::guards::inspect(root, config));
    violations.extend(crate::panics::inspect(root, config));
    violations.extend(crate::neutrals::inspect(root, config));
    for path in files::rust_files(root, config) {
        let relative = files::relative(root, &path);
        inspect_module(&path, &relative, &mut violations);
        if files::code_lines(&path) > config.max_code_lines {
            violations.insert(("file-length".into(), relative.clone()));
        }
        if !has_header(&path, config) {
            violations.insert(("responsibility".into(), relative));
        }
    }
    violations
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
    for line in files::lines(path) {
        if !is_crate_use(&line) {
            continue;
        }
        let rest = line.split("crate::").nth(1).unwrap_or("").trim();
        let internal =
            rest.starts_with(&format!("{own_path}::")) || rest.trim_end_matches(';') == own_path;
        let check = if internal {
            "internal-path"
        } else {
            "module-import"
        };
        violations.insert((check.into(), relative.into()));
        break;
    }
}

fn module_context(relative: &str) -> Option<(Vec<&str>, bool)> {
    let parts: Vec<&str> = relative.split('/').collect();
    let src = parts.iter().rposition(|part| *part == "src")?;
    let own = &parts[src + 1..parts.len() - 1];
    Some((own.to_vec(), parts.last() == Some(&"mod.rs")))
}

fn imports_outside_block(path: &Path) -> bool {
    let mut in_imports = false;
    let mut depth = 0i32;
    for line in files::lines(path) {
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
        return rest
            .find(')')
            .map_or(rest, |end| rest[end + 1..].trim_start());
    }
    rest
}

fn brace_delta(line: &str) -> i32 {
    let opening = i32::try_from(line.matches('{').count()).unwrap_or(i32::MAX);
    let closing = i32::try_from(line.matches('}').count()).unwrap_or(i32::MAX);
    opening - closing
}

fn has_header(path: &Path, config: &Config) -> bool {
    if config.header_prefixes.is_empty() {
        return true;
    }
    for line in files::lines(path) {
        let text = line.trim();
        if text.is_empty() || text.starts_with("#![") {
            continue;
        }
        if config.allow_module_doc && text.starts_with("//!") {
            return true;
        }
        let lower = text.to_ascii_lowercase();
        return config
            .header_prefixes
            .iter()
            .any(|prefix| lower.starts_with(&prefix.to_ascii_lowercase()));
    }
    false
}
