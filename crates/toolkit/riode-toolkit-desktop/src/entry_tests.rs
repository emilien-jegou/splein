//! Tests for the desktop entry parser and launcher search.

use crate::entry::{expand_exec, parse, AppEntry};
use std::path::Path;

const SAMPLE: &str = "\
[Desktop Entry]
Type=Application
Name=Firefox
Name[fr]=Feu
Icon=firefox
Exec=firefox %u
TryExec=firefox
Categories=Network;WebBrowser;
Actions=new-private-window;

[Desktop Action new-private-window]
Name=New Private Window
Exec=firefox --private-window
Icon=firefox-private
";

#[test]
fn a_desktop_file_parses_into_an_entry() {
    let entry = parse()
        .id("firefox")
        .path(Path::new("/x/firefox.desktop"))
        .text(SAMPLE)
        .locale("C")
        .call();
    assert_eq!(entry.name, "Firefox");
    assert_eq!(entry.icon, "firefox");
    assert_eq!(entry.exec, "firefox %u");
    assert_eq!(entry.try_exec.as_deref(), Some("firefox"));
    assert_eq!(entry.categories, vec!["Network", "WebBrowser"]);
    assert!(entry.is_launchable());
}

#[test]
fn the_locale_name_wins_when_it_matches() {
    assert_eq!(
        parse()
            .id("f")
            .path(Path::new("f"))
            .text(SAMPLE)
            .locale("fr")
            .call()
            .name,
        "Feu"
    );
    assert_eq!(
        parse()
            .id("f")
            .path(Path::new("f"))
            .text(SAMPLE)
            .locale("C")
            .call()
            .name,
        "Firefox"
    );
}

#[test]
fn actions_parse_with_their_own_exec() {
    let entry = parse()
        .id("firefox")
        .path(Path::new("/x/firefox.desktop"))
        .text(SAMPLE)
        .locale("C")
        .call();
    let action = entry.action_argv("new-private-window", &[]);
    assert_eq!(
        action,
        Some(vec!["firefox".to_string(), "--private-window".to_string()])
    );
    assert_eq!(entry.action_argv("missing", &[]), None);
}

#[test]
fn field_codes_expand_the_launcher_way() {
    assert_eq!(
        expand_exec("app %u", &["file.txt".into()]),
        vec!["app", "file.txt"]
    );
    assert_eq!(expand_exec("app %% %k", &[]), vec!["app", "%"]);
    assert_eq!(expand_exec("app --x", &[]), vec!["app", "--x"]);
    assert_eq!(
        expand_exec("app \"two words\"", &[]),
        vec!["app", "two words"]
    );
}

#[test]
fn single_quoted_arguments_stay_one_argument() {
    assert_eq!(
        expand_exec("sh -c 'echo two words'", &[]),
        vec!["sh", "-c", "echo two words"],
        "the spec's single quotes quote literally"
    );
    assert_eq!(
        expand_exec("app '%u not a code'", &[]),
        vec!["app", "%u not a code"]
    );
    assert_eq!(
        expand_exec("app 'a \"b' c", &[]),
        vec!["app", "a \"b", "c"],
        "double quotes are literal inside single quotes"
    );
}

#[test]
fn the_localized_name_wins_over_a_later_plain_name() {
    let text = "[Desktop Entry]\nName=Firefox\nName[fr]=Feu\nName=Plain\nExec=x\n";
    assert_eq!(
        parse()
            .id("f")
            .path(Path::new("f"))
            .text(text)
            .locale("fr")
            .call()
            .name,
        "Feu"
    );
    assert_eq!(
        parse()
            .id("f")
            .path(Path::new("f"))
            .text(text)
            .locale("C")
            .call()
            .name,
        "Plain"
    );
}

#[test]
fn hidden_entries_are_not_launchable() {
    let text = "[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n";
    let entry: AppEntry = parse()
        .id("x")
        .path(Path::new("/x.desktop"))
        .text(text)
        .locale("C")
        .call();
    assert!(!entry.is_launchable());
}
