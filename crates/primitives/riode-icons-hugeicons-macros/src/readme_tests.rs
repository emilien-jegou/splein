// Responsibility: Proof that the pages a caller reads say what the set is — the count, the names they
// show, and the error they print.

//! Prose about a set of four thousand files goes stale quietly: a number is one file away from being
//! wrong, and a sample error is one threshold away from being a lie. So both pages a caller meets — the
//! crate's `README.md` and its module docs — are read as data here: the counts are compared against the
//! directory, every `i="…"` inside a code fence is resolved, and each sample refusal is compared
//! against the refusal the macro prints today.

use super::lookup::{suggest, LIMIT};
use crate::catalog::Catalog;

/// The pages a caller reads, as (what to call it, its lines).
///
/// The module docs carry a `//! ` prefix on every line, which is stripped before they are scanned so
/// both pages are read by the same rules.
fn pages() -> Vec<(&'static str, Vec<String>)> {
    let readme = concat!(env!("CARGO_MANIFEST_DIR"), "/../riode-icons-hugeicons/README.md");
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/../riode-icons-hugeicons/src/lib.rs");
    let read = |path: &str| std::fs::read_to_string(path).expect("the component crate ships both pages");
    vec![
        ("README.md", read(readme).lines().map(str::to_string).collect()),
        (
            "src/lib.rs",
            read(docs)
                .lines()
                .map(|line| line.trim_start_matches("//! ").trim_start_matches("//!").to_string())
                .collect(),
        ),
    ]
}

/// The set as the tests see it.
fn catalog() -> Catalog {
    Catalog::load(crate::ICONS)
}

/// A count as the pages write it: `4497` is `4 497`.
fn grouped(value: usize) -> String {
    let digits: Vec<char> = value.to_string().chars().collect();
    let mut out = String::new();
    for (index, digit) in digits.iter().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(' ');
        }
        out.push(*digit);
    }
    out
}

/// Every icon name the pages spell as `i="…"` **inside a Rust fence**.
///
/// The fences matter: a `text` fence holds the sample compile error, and the name in it is the typo the
/// error is about — by design not an icon. Prose is skipped for the same reason, since it writes the
/// shape of a name (`i="…"`) rather than a name.
fn names_in_rust_fences(lines: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_rust = false;
    for line in lines {
        if let Some(info) = line.trim_start().strip_prefix("```") {
            // `ignore` is Rust that is not run, and it is how the module docs show a view.
            in_rust = info.starts_with("rust") || info.starts_with("ignore");
            continue;
        }
        if !in_rust {
            continue;
        }
        let mut rest = line.as_str();
        while let Some(at) = rest.find("i=\"") {
            rest = &rest[at + 3..];
            let Some(end) = rest.find('"') else { break };
            names.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    names
}

/// Every `` `name` `` on one line, in order.
fn backticked(line: &str) -> Vec<String> {
    line.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

#[test]
fn the_count_the_pages_state_is_the_count_of_files() {
    let stated = grouped(catalog().len());
    for (page, lines) in pages() {
        assert!(
            lines.iter().any(|line| line.contains(&stated)),
            "{page} does not state {stated}, which is how many icons ship"
        );
    }
}

#[test]
fn every_name_the_pages_show_is_one_of_the_set() {
    let catalog = catalog();
    for (page, lines) in pages() {
        let names = names_in_rust_fences(&lines);
        assert!(
            !names.is_empty(),
            "{page} shows no icon inside a Rust fence, so this check would pass on nothing"
        );
        for name in &names {
            assert!(
                catalog.resolve(name).is_some(),
                "{page} shows `i=\"{name}\"`, which is not an icon in this set"
            );
        }
    }
}

#[test]
fn the_error_the_pages_print_is_the_error_the_macro_prints() {
    let catalog = catalog();
    let live = suggest("mniuss", &catalog, LIMIT);
    for (page, lines) in pages() {
        let line = lines
            .iter()
            .find(|line| line.contains("help: did you mean"))
            .unwrap_or_else(|| panic!("{page} does not show the error a typo gets"));
        assert_eq!(
            backticked(line),
            live,
            "the sample error in {page} is not the one printed now"
        );
    }
}
