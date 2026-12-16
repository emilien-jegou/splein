// Responsibility: Proof of the suggestion rule — a typo finds its icon, and a stranger finds nothing.

use super::lookup::{distance, suggest, LIMIT, THRESHOLD};

/// The names the shipped set holds, read the way the macro reads them.
fn catalog() -> crate::catalog::Catalog {
    crate::catalog::Catalog::load(crate::ICONS)
}

/// The suggestions for `query`, against the shipped set.
fn nearest(query: &str) -> Vec<String> {
    let names = catalog();
    suggest(query, &names as &[String], LIMIT)
}

#[test]
fn a_transposition_is_one_edit() {
    // `sgin` is what a hand types for `sign`. Without the transposition rule it is two edits away,
    // and a name one keystroke away would rank below one two keystrokes away.
    assert_eq!(distance("sgin", "sign"), 1);
    assert_eq!(distance("minus", "minus"), 0);
    assert_eq!(distance("", "minus"), 5);
    // A transposition *and* a surplus letter is two edits, not one and not three.
    assert_eq!(distance("mniuss", "minus"), 2);
}

#[test]
fn the_nearest_name_is_first() {
    // The head of a name, typed with a transposition and a surplus letter, still names one icon:
    // the tail it never typed is not counted as a mistake.
    assert_eq!(nearest("mniuss").first().map(String::as_str), Some("minus-sign"));
    assert_eq!(nearest("humburger").first().map(String::as_str), Some("hamburger-01"));

    let suggested = nearest("mnius");
    assert_eq!(suggested.first().map(String::as_str), Some("minus-sign"), "{suggested:?}");

    // The exact name comes first; the variants of it share the same head, so they follow.
    let suggested = nearest("minus-sgin");
    assert_eq!(suggested.first().map(String::as_str), Some("minus-sign"), "{suggested:?}");

    // Four at most, and every one of them is a real name.
    let names = catalog();
    let names = &names as &[String];
    let suggested = nearest("settings");
    assert!(suggested.len() <= LIMIT, "{suggested:?}");
    assert!(suggested.iter().all(|name| names.binary_search(name).is_ok()));

    let suggested = nearest("delete");
    assert!(suggested.iter().any(|name| name == "delete-02"), "{suggested:?}");
}

#[test]
fn half_a_name_is_enough() {
    // A person asks for `min` before knowing the stem; a prefix is the strongest honest signal there
    // is, and it has to outrank a coincidental spelling match.
    assert!(nearest("min").iter().any(|name| name == "minus-sign"));
    assert_eq!(nearest("center").first().map(String::as_str), Some("center-focus"));
    // `min` has seventeen prefix-matches and the list holds four; the short names are the near ones.
    let names = catalog();
    assert!(
        names.iter().filter(|name| name.starts_with("min")).count() > LIMIT,
        "the case the cap exists for"
    );
}

#[test]
fn a_stranger_gets_no_guess() {
    // Nothing in the set is near these, and a made-up name would be a wrong word taught to the
    // author — worse than silence. `trash` is the case in point: `bash` and `tram` are one
    // substitution away and mean nothing.
    assert!(nearest("trash").is_empty(), "{:?}", nearest("trash"));
    assert!(nearest("zzzzqqqq").is_empty(), "{:?}", nearest("zzzzqqqq"));
    assert!(nearest("").is_empty());
    assert!(nearest("   ").is_empty());
    assert!(nearest("my-own-logo").is_empty());
}

#[test]
fn the_threshold_is_where_the_documented_cases_say() {
    // The floor is a claim about two names: one has to clear it, the other must not.
    let above = 1.0 - distance("mniuss", "minus") as f32 / 6.0;
    assert!(above >= THRESHOLD, "{above}");
    let below = 1.0 - distance("trash", "bash") as f32 / 5.0;
    assert!(below < THRESHOLD, "{below}");
}

#[test]
fn the_error_says_the_word_to_write_when_the_spelling_is_a_near_miss() {
    let catalog = catalog();
    let refusal = catalog.refusal("Minus_Sign");
    assert!(refusal.contains("write `i=\"minus-sign\"`"), "{refusal}");
    let refusal = catalog.refusal("minus-sign.svg");
    assert!(refusal.contains("no `.svg` extension"), "{refusal}");
}

#[test]
fn the_error_offers_names_and_says_what_the_set_is() {
    let catalog = catalog();
    let refusal = catalog.refusal("mnius");
    assert!(refusal.contains("did you mean"), "{refusal}");
    assert!(refusal.contains("`minus-sign`"), "{refusal}");
    // At most four names offered, each one backticked.
    let (_, offer) = refusal.split_once("did you mean ").expect("an offer");
    assert_eq!(offer.matches('`').count(), 2 * LIMIT, "{offer}");
    let refusal = catalog.refusal("my-own-logo");
    assert!(refusal.contains("file stems"), "{refusal}");
    assert!(refusal.contains("@hugeicons/static"), "{refusal}");
    let empty = catalog.refusal("   ");
    assert!(empty.contains("empty"), "{empty}");
}

#[test]
fn every_name_the_catalog_carries_is_a_file_it_ships() {
    // The gate on the set itself: a catalog entry with no file behind it is an icon whose name
    // compiles and whose picture is blank, which is the failure this crate exists to prevent.
    let catalog = catalog();
    assert!(catalog.len() > 4_000, "the set is {} names", catalog.len());
    let missing = catalog.missing();
    assert!(missing.is_empty(), "no file for {missing:?}");
}

#[test]
fn the_vendors_ink_becomes_the_callers_and_nothing_else_moves() {
    let document = r##"<svg width="24" height="24"><path d="M20 12L4 12" stroke="#141B34" stroke-width="1.5"/><path d="M0 0h1v1z" fill="#FF0000"/></svg>"##;
    let rewritten = crate::current_ink(document);
    assert!(rewritten.contains(r#"stroke="currentColor""#), "{rewritten}");
    // Another colour an individual mark states is left exactly as the file has it.
    assert!(rewritten.contains(r##"fill="#FF0000""##), "{rewritten}");
    // And every coordinate survives untouched.
    assert!(rewritten.contains(r#"d="M20 12L4 12""#), "{rewritten}");
}
