// Responsibility: Every shader source in this crate is reached by an `include_str!` — nothing shipped,
// nothing silently stale.

//! Shader text that no build reads is a second copy of the program, and it diverges: this crate held
//! two unreferenced `modular_glass.wgsl` files that were no longer identical to each other by the time
//! anyone looked (`roadmap/crate-migration.md` C13).
//!
//! The rule is one line: every `.wgsl` under `src/` is the target of an `include_str!` in some `.rs` of
//! the same crate. A file that is deliberately *not* compiled in has to say so by name, below, with the
//! reason — so "no build reads it" is a statement someone made rather than a fact nobody noticed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Shaders this crate does not compile in, and why.
///
/// `effect/effect_abi.wgsl` is the effect-ABI header a client prepends to a wire module: it is read at
/// **build time** by `plugins/riode-shader-glue` (`src/main.rs`), which compiles it for the compositor
/// plugin. Shipping it inside `src/` is how the two halves of that ABI travel together, and the plugin
/// names the path, so moving it silently breaks the plugin's default input.
const REACHED_FROM_OUTSIDE: &[(&str, &str)] = &[(
    "effect/effect_abi.wgsl",
    "read by plugins/riode-shader-glue, which transpiles it to GLSL for the compositor plugin",
)];

fn shaders(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable source tree") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            shaders(&path, out);
        } else if path.extension().is_some_and(|e| e == "wgsl") {
            out.insert(path.canonicalize().expect("a canonical shader path"));
        }
    }
}

/// Every `include_str!` target in this crate, resolved against the file that names it.
fn includes(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable source tree") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            includes(&path, out);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a readable source file");
        let parent = path.parent().expect("a file has a parent");
        for target in include_targets(&source) {
            let resolved = parent.join(target);
            if let Ok(canonical) = resolved.canonicalize() {
                out.insert(canonical);
            }
        }
    }
}

/// The quoted targets of every `include_str!(…)` in one source file.
fn include_targets(source: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("include_str!(") {
        rest = &rest[at + "include_str!(".len()..];
        let Some(open) = rest.find('"') else { break };
        let tail = &rest[open + 1..];
        let Some(close) = tail.find('"') else { break };
        targets.push(&tail[..close]);
        rest = &tail[close..];
    }
    targets
}

/// The rule, and the one documented exception.
#[test]
fn every_shader_is_reached_by_an_include() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeSet::new();
    shaders(&src, &mut found);
    let mut reached = BTreeSet::new();
    includes(&src, &mut reached);

    let excused: BTreeSet<PathBuf> = REACHED_FROM_OUTSIDE
        .iter()
        .map(|(path, _)| src.join(path).canonicalize().expect("the excused shader exists"))
        .collect();

    let dead: Vec<_> = found.difference(&reached).filter(|s| !excused.contains(*s)).collect();
    assert!(
        dead.is_empty(),
        "shader sources no `include_str!` reaches: {dead:#?} — compile them in, or list them in \
         REACHED_FROM_OUTSIDE with the reason"
    );

    for (path, _) in REACHED_FROM_OUTSIDE {
        let file = src.join(path);
        assert!(file.exists(), "{path} is excused but gone; delete the exception");
        assert!(
            !reached.contains(&file.canonicalize().unwrap()),
            "{path} is excused but now compiled in; drop the exception"
        );
    }
}
