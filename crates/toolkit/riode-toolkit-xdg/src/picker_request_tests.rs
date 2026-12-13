// Responsibility: Proof that a portal answer becomes the paths the app sees, and that the options say what was asked.

use std::collections::HashMap;
use std::path::PathBuf;

use super::{filters, interpret, open_options, save_options};
use crate::picker::{FileFilter, Picked, PickerOptions};
use zbus::zvariant::OwnedValue;

/// A portal success becomes paths, decoded, in the order the desktop reported them.
#[test]
fn a_success_becomes_decoded_paths() {
    let results = uris(&["file:///home/you/My%20Notes.txt", "file:///home/you/b.txt"]);
    assert_eq!(
        interpret(0, &results),
        Picked::Files(vec![
            PathBuf::from("/home/you/My Notes.txt"),
            PathBuf::from("/home/you/b.txt"),
        ])
    );
}

/// A dismissal is a cancellation, not a refusal — the app has to tell them apart.
#[test]
fn a_dismissal_is_a_cancellation() {
    assert_eq!(interpret(1, &uris(&[])), Picked::Cancelled);
    assert_eq!(interpret(1, &HashMap::new()), Picked::Cancelled);
}

/// Anything else is the desktop refusing, and the code is carried so the log says why.
#[test]
fn a_refusal_carries_its_code() {
    match interpret(2, &HashMap::new()) {
        Picked::Failed(reason) => assert!(reason.contains('2'), "reason: {reason}"),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// A reply naming only documents this app cannot open as files is a failure, not an empty choice.
#[test]
fn a_reply_with_no_local_path_is_a_failure() {
    let results = uris(&["smb://share/report.pdf"]);
    assert!(matches!(interpret(0, &results), Picked::Failed(_)));
    assert!(matches!(interpret(0, &HashMap::new()), Picked::Failed(_)));
}

/// The open dialog asks for what the caller asked for, and nothing else.
#[test]
fn open_options_say_only_what_was_asked() {
    let plain = open_options(&PickerOptions::new("Open"));
    assert!(!plain.contains_key("multiple"), "a single file is the default");
    assert!(!plain.contains_key("directory"));
    assert!(!plain.contains_key("accept_label"));
    assert!(!plain.contains_key("filters"), "no filters means any file");

    let many = open_options(
        &PickerOptions::new("Open images")
            .multiple()
            .directory()
            .accept_label("Use this folder"),
    );
    assert_eq!(many.get("multiple").and_then(as_bool), Some(true));
    assert_eq!(many.get("directory").and_then(as_bool), Some(true));
    assert_eq!(
        many.get("accept_label").and_then(as_string),
        Some("Use this folder".to_string())
    );
}

/// A save dialog carries the proposed name, and never the open-only flags.
#[test]
fn save_options_carry_the_name() {
    let options = save_options(&PickerOptions::new("Save as").current_name("notes.txt"));
    assert_eq!(
        options.get("current_name").and_then(as_string),
        Some("notes.txt".to_string())
    );
    assert!(!options.contains_key("multiple"));
    assert!(!options.contains_key("directory"));
}

/// The type dropdown is the portal's `a(sa(us))`, with kind 0 — the only kind the spec defines.
#[test]
fn filters_encode_as_the_portal_expects() {
    let encoded = filters(&[
        FileFilter::new("Images", ["*.png".to_string(), "*.jpg".to_string()]),
        FileFilter::new("Anything", ["*".to_string()]),
    ]);
    let decoded: Vec<(String, Vec<(u32, String)>)> = encoded.try_into().expect("a(sa(us))");
    assert_eq!(
        decoded,
        vec![
            (
                "Images".to_string(),
                vec![(0, "*.png".to_string()), (0, "*.jpg".to_string())]
            ),
            ("Anything".to_string(), vec![(0, "*".to_string())]),
        ]
    );
}

/// The `uris` result a portal success carries.
fn uris(values: &[&str]) -> HashMap<String, OwnedValue> {
    let owned: Vec<String> = values.iter().map(|value| (*value).to_string()).collect();
    let mut results = HashMap::new();
    results.insert("uris".to_string(), super::owned(owned));
    results
}

/// One option as a bool, when it is one.
fn as_bool(value: &OwnedValue) -> Option<bool> {
    bool::try_from(value.clone()).ok()
}

/// One option as a string, when it is one.
fn as_string(value: &OwnedValue) -> Option<String> {
    String::try_from(value.clone()).ok()
}

#[cfg(test)]
#[path = "picker_tests.rs"]
mod picker_tests;
