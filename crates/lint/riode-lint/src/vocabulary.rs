// Responsibility: Enforces who owns a spelling — a paint family is not core's word, and a grammar
// family has exactly one editor.

//! Two rules, one question: **when a new production arrives, whose commit is it?**
//!
//! `roadmap/crate.md` splits the spelling families by *editor*, not by value type, because that is
//! what decides how expensive a new production is. Adding `fill="glass(…)"` needs an arm in the
//! paint grammar, and while that grammar lived at the core rung the change was a cross-owner commit
//! to a crate core also depends on. The first rule here is the residue of that split: a module name
//! may not appear under two editors, because a name that exists twice is a name that will drift.
//!
//! The second is the same question one level down. Core owns *mechanisms* — `Color`, `Pass`,
//! `MaskOp`, the coverage algebra a mask is evaluated with — and the vocabulary owns the *families*
//! that compose them: shadow, stroke, filter, gradient, glass. A `struct Shadow` in core would mean
//! the twelfth family needs a core commit, which is precisely the ladder the crate refactor exists
//! to keep pointing one way. So the rule refuses a family as a *declared type name* in the neutral
//! roots and says nothing about prose, a geometry verb (`stroke_triangles` walks a polyline into a
//! ribbon) or a field: the leak is a type another crate would have to name.

use std::collections::BTreeMap;
use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::Config;

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    paint_families(root, config, &mut violations);
    spelling_editors(root, config, &mut violations);
    violations
}

/// Refuses a paint family declared as a type inside a neutral root.
fn paint_families(root: &Path, config: &Config, violations: &mut Violations) {
    if config.paint_families.is_empty() || config.paint_family_roots.is_empty() {
        return;
    }
    for dir in &config.paint_family_roots {
        for path in rust_files(&root.join(dir)) {
            let relative = files::relative(root, &path);
            for name in declared_types(&path) {
                if config
                    .paint_families
                    .iter()
                    .any(|family| family.eq_ignore_ascii_case(&name))
                {
                    violations.insert((
                        "paint-family".into(),
                        format!("{relative}: declares `{name}` — that family is the vocabulary's"),
                    ));
                }
            }
        }
    }
}

/// Refuses a grammar module that lives under two editors.
fn spelling_editors(root: &Path, config: &Config, violations: &mut Violations) {
    if config.spelling_editors.len() < 2 {
        return;
    }
    let mut owners: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for editor in &config.spelling_editors {
        for name in module_names(&root.join(&editor.path)) {
            owners.entry(name).or_default().push(&editor.name);
        }
    }
    for (name, editors) in owners {
        if editors.len() < 2 {
            continue;
        }
        violations.insert((
            "spelling-editor".into(),
            format!(
                "the spelling family `{name}` is edited in {} — one family, one editor",
                editors.join(" and ")
            ),
        ));
    }
}

/// The names a file declares as a type: `struct`, `enum`, `trait`, `union`, `type`.
fn declared_types(path: &Path) -> Vec<String> {
    const KEYWORDS: [&str; 5] = ["struct", "enum", "trait", "union", "type"];
    let mut out = Vec::new();
    for line in files::lines(path) {
        let line = line.trim_start();
        let line = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub(crate)"))
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        if !KEYWORDS.contains(&keyword) {
            continue;
        }
        let Some(name) = words.next() else { continue };
        let name: String = name
            .chars()
            .take_while(|character| character.is_alphanumeric() || *character == '_')
            .collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out
}

/// The module names a grammar crate's `src/` declares, minus their test modules.
fn module_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("rs") {
                return None;
            }
            let stem = path.file_stem()?.to_str()?;
            // A test module is not an editor: it is the same family, tested where it lives.
            if stem.ends_with("_tests") || stem == "lib" || stem == "mod" {
                return None;
            }
            Some(stem.to_owned())
        })
        .collect()
}

fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
#[path = "vocabulary_tests.rs"]
mod tests;
