// Responsibility: The Riode workspace's lint policy — every rule the tree is held to, in one place.

use riode_lint::{Config, ForbiddenManifestDependency, LadderRung, LicenseOverride, SpellingEditor};

/// The Riode workspace policy. The TOML file only carries deliberate overrides.
pub(crate) fn riode_preset() -> Config {
    Config {
        roots: vec![
            "crates".into(),
            "examples".into(),
            "bench".into(),
            "plugins".into(),
        ],
        skip_dirs: vec![
            "target".into(),
            "node_modules".into(),
            "keep_dont_delete".into(),
            "maio".into(),
            "rsx".into(),
            ".git".into(),
        ],
        max_code_lines: 250,
        header_prefixes: vec![
            "// Responsibility:".into(),
            "// Single responsibility:".into(),
        ],
        allow_module_doc: true,
        baseline: "scripts/riode-project-lint-baseline.txt".into(),
        clippy_baseline: "scripts/riode-project-lint-clippy-baseline.json".into(),
        // The boundary is core's, not the vocabulary's: `riode-primitives` owns the `<img>` tag and
        // therefore its loader and its Maio processor, while core must never decode a picture or
        // link the asset pipeline (C11).
        forbidden_manifest_dependencies: [
            ("crates/core/riode-core/Cargo.toml", "maio"),
            ("crates/core/riode-core/Cargo.toml", "maio-core"),
            ("crates/core/riode-core/Cargo.toml", "maio-compiler"),
            ("crates/core/riode-core/Cargo.toml", "image"),
        ]
        .into_iter()
        .map(|(manifest, dependency)| ForbiddenManifestDependency {
            manifest: manifest.into(),
            dependency: dependency.into(),
        })
        .collect(),
        // The facade is where the tree promises `--no-default-features`, so its subtree is where
        // that promise is checked: one internal edge that leaves `default-features` on re-enables
        // for the whole build what the caller turned off. See `roadmap/audit.md` A18.
        feature_opt_out_roots: vec!["crates/riode/Cargo.toml".into()],
        crate_owners: crate_owners(),
        ladder: ladder(),
        // One licence, stated once in `[workspace.package]` (`Cargo.toml`). Two families are the
        // exception but for different reasons, and neither may inherit — inheriting would quietly
        // give them the workspace's licence:
        //
        // - `maio` is a standalone asset engine for projects that never heard of riode.
        // - `riode-rsx` is a fork of the MIT `rstml`, relicensed Apache-2.0 (`LICENSE-MIT` keeps the
        //   upstream notice beside it).
        crate_license: "OSL-3.0".into(),
        license_overrides: vec![
            LicenseOverride {
                prefix: "crates/maio".into(),
                license: "Apache-2.0".into(),
            },
            LicenseOverride {
                prefix: "crates/primitives/rsx".into(),
                license: "Apache-2.0".into(),
            },
        ],
        publish_crates: vec!["crates/riode".into(), "crates/primitives".into()],
        publish_families: publish_families(),
        paint_family_roots: vec!["crates/core/riode-core/src".into()],
        paint_families: paint_families(),
        spelling_editors: spelling_editors(),
        // Empty here: the panic allow-list is policy, so it lives in the RON file
        // next to the reason for each entry.
        panic_allow: Vec::new(),
        // Demos and dev tools: a panic there is the developer's own terminal.
        // The rule's scope, expressed where the layout is — not inside riode-lint.
        panic_skip: vec!["examples".into(), "bench".into(), "plugins".into()],
        // Empty here too: a crate names itself in the RON file once it has
        // finished migrating, which makes the ratchet a project decision.
        practice_deny: Vec::new(),
        // Empty here: which modules are backend-neutral is a project fact, so it
        // lives in the RON file beside the reason (it names the three core
        // modules the Zero-GPU contract is about).
        neutral_roots: Vec::new(),
        // The only rule whose subject is the tests themselves: an assertion that
        // cannot fail is a gate that reads as evidence, and it hides nothing in a
        // fixture but everything in a regression test (`roadmap/lint-guidelines.md`).
        scan_tests: vec!["vacuous-assertion".into()],
    }
}

/// A rung of the ladder is a folder (`roadmap/crate.md`). Ten owners, and a crate that belongs to
/// none of them is a crate nobody owns.
fn crate_owners() -> Vec<String> {
    [
        "riode",
        "primitives",
        "core",
        "engines",
        "platforms",
        "shims",
        "toolkit",
        "maio",
        "bench",
        "lint",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Top rung first: an edge may read downwards and may never point back up.
///
/// `maio` sits at the bottom on purpose — it is a standalone asset engine, so every `riode-*` crate
/// is above it and the one edge that would break that promise is the one the rule refuses. Same for
/// the two grammar crates: `crates/core/grammar` is a rung below `crates/core` because the longest
/// configured prefix wins. A shim re-exports a whole platform or backend under one name, so it reads
/// both and sits above them.
fn ladder() -> Vec<LadderRung> {
    [
        ("crates/lint", "the lint crates"),
        ("crates/bench", "riode-bench"),
        ("crates/shims", "a shim crate"),
        ("crates/platforms", "a platform crate"),
        ("crates/riode", "riode"),
        ("crates/engines", "the backend"),
        ("crates/primitives", "riode-primitives"),
        ("crates/toolkit", "a toolkit crate"),
        ("crates/core", "riode-core"),
        ("crates/core/grammar", "riode-grammar"),
        ("crates/maio", "maio"),
    ]
    .into_iter()
    .map(|(prefix, name)| LadderRung {
        prefix: prefix.to_owned(),
        name: name.to_owned(),
    })
    .collect()
}

/// The families an app adds beside the two products, and `maio`, which is a product of its own for
/// projects that never heard of riode. The shims and the platform crates are not here: they are
/// parked, so "nobody installs this today" is true.
fn publish_families() -> Vec<String> {
    ["crates/engines", "crates/toolkit", "crates/maio"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The families the vocabulary owns. Core may name the mechanisms a family is built from — `Color`,
/// `Pass`, `MaskOp`, the coverage algebra — and may not name the family itself: the twelfth family
/// would then be a core commit.
fn paint_families() -> Vec<String> {
    [
        "Gradient", "Glass", "Radial", "Shadow", "Stroke", "Filter", "Brush", "Texture", "Sampler",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// One family, one editor. The kit (`text`, `error`, `finite`, `spelling`, `namespace`) is shared,
/// and a *family* module under two editors is a name that will drift.
fn spelling_editors() -> Vec<SpellingEditor> {
    [
        ("crates/core/grammar/src", "riode-grammar"),
        ("crates/primitives/grammar/src", "riode-primitives/grammar"),
    ]
    .into_iter()
    .map(|(path, name)| SpellingEditor {
        path: path.to_owned(),
        name: name.to_owned(),
    })
    .collect()
}
